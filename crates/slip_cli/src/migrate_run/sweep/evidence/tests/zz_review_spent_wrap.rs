//! Review probe: during an isolated pin trial a carried wrap that was
//! active (and failed) in the comparison just judged is dropped from the
//! trial image. The trial then changes two things against its baseline:
//! the half's pins AND the wrap's removal. The PR keeps an unchanged
//! site's last judged *spelling* for this reason (skip_known), but not a
//! carried *write*. Desired: the isolated image differs from its baseline
//! only by the half's pins (keep the judged wrap, or judge its removal
//! separately).
use super::*;
use slip_model::migrate::MigrateRule;

fn split() -> (Projection, Physical, Baseline) {
    let (table, ladders) = fixture();
    let mut p = Projection { ladders, ..Projection::default() };
    let audit = &mut p.trace.ledger.audit;
    propose(audit, &table, &p.ladders, 1, at(1), A);
    propose(audit, &table, &p.ladders, 1, at(2), B);
    let mut before = image(1, &[HELD]);
    before.accepted.extend([FIRST, SECOND, THIRD]);
    let mut batch = image(2, &[HELD, A, PEER, B]);
    batch.rejected.extend([FIRST, SECOND, THIRD]);
    let mut blame = blame::Round::default();
    audit.measure(Some(&before), &batch, &mut blame, &p.ladders, &table);
    assert_eq!(
        audit.decide(&mut p.trace.decisions, 2, &batch.pins, &blame, &p.ladders),
        Some(before.pins.clone())
    );
    before.verify_round = 3;
    judge(&mut p, &table, &batch, &before, blame::Round::default());
    (p, table, before)
}

fn judge(
    p: &mut Projection,
    table: &Physical,
    prev: &Baseline,
    next: &Baseline,
    mut blame: blame::Round,
) {
    let audit = &mut p.trace.ledger.audit;
    audit.measure(Some(prev), next, &mut blame, &p.ladders, table);
    p.trace.replacement =
        audit.decide(&mut p.trace.decisions, next.verify_round, &next.pins, &blame, &p.ladders);
}

#[test]
fn zz_review_isolated_trial_keeps_the_judged_wrap() {
    let (mut previous, table, at, live) = physical_tests::wrap_and_forwarder();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let mut blame = blame::Round::default();
    blame.binding(at.clone(), true);
    previous.observe_judgment(
        1,
        &table,
        &[],
        &live,
        &publication_tests::checked(),
        &publication::Verdict { verify_round: 1, checked: true, ..Default::default() },
        &BTreeSet::new(),
        &mut blame,
        Digest([7; 32]),
    );
    previous.step_before_replan(&mut blame, 1, cx, &live);
    // The wrap is in the image of the comparison that precedes the trial.
    assert_eq!(previous.trials.active_writes().next(), Some((&at, "wrap")));
    let prior: Vec<_> = previous.trials.active_writes().map(|(_, k)| k).collect();
    let prior_sites = previous.ladders.sites.clone();
    previous.trace.cursor.spend(&at, "wrap");
    previous.remember_writes();
    let (mut queued, _, baseline) = split();
    assert!(queued.reserve_half(&baseline.pins, &blame::Round::default()));
    queued.trace.cursor = previous.trace.cursor;
    queued.trace.ledger.refuted = previous.trace.ledger.refuted;
    let (mut retry, _, _, _) = physical_tests::wrap_and_forwarder();
    retry.resume(queued.trace);
    retry.read_ledger(&table, &live, None, None, 4).unwrap();
    retry.replay_writes(cx, &live);
    let writes: Vec<_> = retry.trials.active_writes().map(|(_, k)| k).collect();
    // Same writes (both ends of the wrap) and the same ladder as the
    // comparison before the trial.
    assert_eq!(writes, prior, "isolated trial image dropped the judged wrap: {writes:?}");
    assert_eq!(retry.ladders.sites, prior_sites);
}
