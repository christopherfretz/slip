use super::*;

fn checkpoint(run: &Run, mut blame: blame::Round) -> Value {
    let judged = run.p.trace.ledger.previous.as_ref().unwrap();
    let row = blame.json(run.round, &judged.overlay, &checked(false), &publication_tests::report());
    assert_eq!(row.get("no_verdict"), Some(&keys(&BTreeSet::from([OTHER]))));
    row.get("isolation").unwrap().clone()
}

#[test]
fn wp523_incomplete_rollback_never_becomes_a_control() {
    for restore in [false, true] {
        let (mut run, _) = pairs(4, false);
        assert!(run.judge(&[THIRD]).1);
        let rollback = run.writes();
        if restore {
            assert!(run.judge(&[]).1); // valid first control
            assert!(run.judge(&[THIRD]).1);
            assert!(run.judge(&[THIRD]).1); // both halves failed, restore before fresh work
            assert_eq!(run.writes(), rollback);
        }
        let (blame, more) = run.judge_rows_missing(&[THIRD], None, &[], &[OTHER]);
        let row = checkpoint(&run, blame);
        assert_eq!(row.get("stage").unwrap().as_str(), Some("incomplete"));
        let round = if restore { json_u64(3) } else { Value::Null };
        assert_eq!(row.get("control_round"), Some(&round));
        assert_eq!(row.get("not_caused"), Some(&keys(&BTreeSet::new())));
        assert!(!more);
        assert!(run.p.trace.isolation.is_none());
        assert!(run.p.trace.decisions.schedule.waiting.is_empty());
        assert!(run.p.trace.ledger.audit.pending.is_empty());
        assert_eq!(run.writes(), rollback);
        for e in run.elements() {
            assert_eq!(e.state, "unattributed");
            assert_eq!(e.reapplied, usize::from(restore));
            assert_eq!(e.isolation.as_ref().unwrap().state, "incomplete");
        }
    }
}

#[test]
fn wp523_incomplete_subset_neither_advances_nor_splits() {
    let (mut run, _) = pairs(4, false);
    assert!(run.judge(&[THIRD]).1);
    let rollback = run.writes();
    assert!(run.judge(&[]).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [0, 1]);
    assert_ne!(run.writes(), rollback);
    let (blame, more) = run.judge_rows_missing(&[], None, &[], &[OTHER]);
    let row = checkpoint(&run, blame);
    assert_eq!(row.get("stage").unwrap().as_str(), Some("incomplete"));
    assert_eq!(row.get("control_round"), Some(&json_u64(3)));
    assert_eq!(row.get("elements"), Some(&ids(&[0, 1])));
    assert!(run.elements().iter().all(|e| e.state == "unattributed"));
    assert!(run.p.trace.decisions.schedule.waiting.is_empty());
    assert!(run.elements().iter().all(|e| e.isolation.as_ref().unwrap().state == "incomplete"));
    assert!(run.p.trace.ledger.audit.pending.is_empty());
    assert_eq!(run.writes(), rollback);
    assert!(more);
    let (restored, more) = run.judge(&[]);
    assert!(!more);
    assert_eq!(restored.isolation.unwrap().get("control_round"), Some(&json_u64(3)));
}

#[test]
fn wp523_fresh_pair_adding_a_row_to_a_rejected_reader_gets_its_own_rollback() {
    use slip_reduce::ladder::{Piece, Proposal};
    let (mut run, _) = pairs(4, false);
    let at = site(b"/fresh", 5, 6);
    let mut props = Proposals::default();
    props.add(Proposal {
        site: at.clone(),
        rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
        subjects: vec![KEY],
        unit: vec![],
    });
    run.p.ladders.sites.extend(props.reduce(|_, _| Base { rank: u32::MAX, start: false }).sites);
    let split = blame::directives::Split {
        end: 8,
        key: KEY,
        path: MigrateRule::parse("legacy", "acme").unwrap().from,
    };
    run.p.splits.entry(at.clone()).or_default().insert(split);

    let old = &["old"];
    assert!(run.judge_rows(&[THIRD], None, old).1);
    assert!(run.judge_rows(&[THIRD], None, old).1);
    assert!(run.judge_rows(&[THIRD, OTHER], None, old).1); // split [0,1]
    assert_eq!(run.p.trace.ledger.audit.pending, [2, 3]);
    assert!(run.judge_rows(&[THIRD], Some(at), old).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [4]); // fresh pair alone
    let slot = run.elements()[4].change.clone().unwrap();
    let write = run.writes()[&slot].clone();

    let extra = &["old", "fresh"];
    let (turn, more) = run.judge_rows(&[THIRD], None, extra);
    assert!(more);
    assert!(turn.newly_rejected.is_empty());
    let row = turn.isolation.unwrap();
    assert_eq!(row.get("added_evidence"), Some(&keys(&BTreeSet::from([THIRD]))));
    assert_eq!(row.get("stage").unwrap().as_str(), Some("unattributed"));
    assert_eq!(row.get("elements"), Some(&ids(&[4])));
    assert_eq!(run.elements()[4].state, "unattributed");
    assert!(!run.writes().contains_key(&slot));
    let (rollback, more) = run.judge_rows(&[THIRD], None, old);
    assert!(more);
    assert_eq!(rollback.isolation.unwrap().get("stage").unwrap().as_str(), Some("control"));
    // The reserved siblings keep their positions ahead of the new solo.
    for id in [0, 1] {
        assert_eq!(run.p.trace.ledger.audit.pending, [id]);
        assert!(!run.writes().contains_key(&slot));
        assert!(run.judge_rows(&[THIRD], None, old).1);
    }
    assert_eq!(run.p.trace.ledger.audit.pending, [4]);
    assert_eq!(run.writes()[&slot], write);
    assert!(run.judge_rows(&[THIRD], None, extra).1);
    assert_eq!(run.elements()[4].state, "refuted");
    assert_eq!(run.elements()[4].harmed, BTreeSet::from([THIRD]));
    assert!(!run.writes().contains_key(&slot));
    assert!(!run.judge_rows(&[THIRD], None, old).1);
}
