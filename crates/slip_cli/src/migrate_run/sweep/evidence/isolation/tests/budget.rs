use super::*;

#[test]
fn wp543_save_the_judged_control_before_dispatching_its_sibling() {
    let (mut run, _) = pairs(2, false);
    assert!(run.judge(&[THIRD]).1);
    assert!(run.p.trace.ledger.best.is_none(), "the failed bundle is not a control");
    let rollback = run.writes();
    assert!(run.judge(&[THIRD]).1);
    let first = run.writes();
    assert_ne!(first, rollback);
    let control = run.p.trace.ledger.best.as_ref().unwrap();
    assert_eq!(control.verify_round, 3);
    assert_eq!(control.rejected, BTreeSet::from([THIRD]));

    // The first half helps. The second is now installed, but is unjudged.
    assert!(run.judge(&[]).1);
    assert_ne!(run.writes(), first);
    assert_eq!(run.p.trace.ledger.best.as_ref().unwrap().verify_round, 4);
    assert!(run.p.select_best(&run.pins));
    assert_eq!(run.writes(), first);
}

#[test]
fn wp543_select_the_last_complete_control_when_the_queue_runs_out_of_time() {
    for rejected in [vec![], vec![OTHER]] {
        let (mut run, _) = pairs(2, false);
        assert!(run.judge(&[THIRD]).1);
        let rollback = run.writes();
        assert!(run.judge(&[THIRD]).1);
        let first = run.writes();
        assert_ne!(first, rollback);
        run.can_probe = false;
        assert!(run.judge(&rejected).1);
        let accepted = rejected.is_empty();
        let expected = if accepted { first } else { rollback };
        assert_eq!(run.writes(), expected);
        assert_eq!(run.p.trace.terminal, Some(if accepted { 4 } else { 3 }));
        assert!(run.p.trace.isolation.is_none());
        let sibling = &run.elements()[1];
        assert_eq!(sibling.reapplied, 0);
        assert_eq!(sibling.isolation.as_ref().unwrap().state, "judge_budget");
    }
}

#[test]
fn wp543_a_bundle_clearing_more_sites_but_regressing_a_reader_is_not_a_control() {
    let (mut run, _) = pairs(4, false);
    assert!(run.judge(&[THIRD]).1);
    let rollback = run.writes();
    // This independent site is still refuted on the rollback.
    let independent = site(b"/reader", 40, 41);
    assert!(run.judge_at(&[THIRD], Some(independent)).1);
    let before = run.p.trace.ledger.best.clone().unwrap();
    assert_eq!(before.refuted.len(), 1);
    assert!(before.accepted.contains(&OTHER));

    // Two edits clear it and the original reader. They lose another
    // reader. A score-only comparison would now prefer the bundle.
    run.can_probe = false;
    let (failed, _) = run.judge(&[OTHER]);
    assert_eq!(failed.isolation.unwrap().get("stage").unwrap().as_str(), Some("harm"));
    let current = run.p.trace.ledger.previous.as_ref().unwrap();
    assert_eq!(current.score.0, before.score.0);
    assert!(current.score.1 < before.score.1);
    assert_eq!(run.p.trace.ledger.best.as_ref().unwrap().verify_round, before.verify_round);
    assert_eq!(run.p.trace.terminal, Some(before.verify_round));
    assert_eq!(run.writes(), rollback);
}

#[test]
fn wp543_reader_count_precedes_sites_and_ties_keep_the_earlier_control() {
    let (mut run, _) = pairs(2, false);
    assert!(run.judge(&[THIRD]).1);
    let site = site(b"/reader", 20, 21);
    assert!(run.judge_at(&[THIRD], Some(site.clone())).1);
    let control = run.p.trace.ledger.best.clone().unwrap();
    assert_eq!(control.score.0, 1);
    assert_eq!(control.score.1, 1);
    // Compare two complete controls directly, independent of the
    // scheduler's refusal to adopt harmful trials in the first place.
    let mut next = control.clone();
    next.verify_round += 1;
    next.score.3 += 1;
    let mut blame = blame::Round::default();
    blame.binding(site, false);
    run.p.trace.ledger.previous = Some(next.clone());
    run.p.save_best(&run.pins, &blame, &run.table, &BTreeSet::new());
    assert_eq!(run.p.trace.ledger.best.as_ref().unwrap().verify_round, control.verify_round);

    next.rejected.insert(OTHER);
    next.accepted.remove(&OTHER);
    next.refuted.clear();
    next.score = (2, 0, 0, next.verify_round);
    run.p.trace.ledger.previous = Some(next);
    run.p.save_best(&run.pins, &blame::Round::default(), &run.table, &BTreeSet::new());
    assert_eq!(run.p.trace.ledger.best.as_ref().unwrap().verify_round, control.verify_round);
}
