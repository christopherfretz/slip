//! Drive the judge, decision and dispatch paths with explicit reader votes.
use super::*;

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
fn wp522_directly_refuted_half_rolls_back_before_its_sibling() {
    let (mut p, table, mut base) = split();
    assert!(p.reserve_half(&base.pins, &blame::Round::default()));
    let mut bad = image(4, &[HELD, B]);
    assert_eq!(p.trace.replacement.take(), Some(bad.pins.clone()));
    bad.refuted.insert(SiteId::new(&p.ladders, &at(2), &Rung::Base));
    bad.rejected.insert(FIRST);
    let mut blame = blame::Round::default();
    blame.binding(at(2), false);
    blame.first.insert(FIRST, blame::Target::Unedited(at(2)));
    judge(&mut p, &table, &base, &bad, blame);
    assert_eq!(p.trace.replacement.take(), Some(base.pins.clone()));
    let schedule = p.trace.decisions.schedule(4, false).unwrap();
    let [sibling] = schedule.as_array().unwrap() else { panic!() };
    assert_eq!(sibling.get("scheduled_pass"), Some(&json_u64(6)));
    assert_eq!(sibling.get("latest_pass"), Some(&json_u64(6)));
    assert_eq!(sibling.get("elements"), Some(&Value::Array(vec![json_u64(0)])));
    base.verify_round = 5;
    judge(&mut p, &table, &bad, &base, blame::Round::default());
    assert!(p.reserve_half(&base.pins, &blame::Round::default()));
    let good = image(6, &[HELD, A, PEER]);
    assert_eq!(p.trace.replacement.take(), Some(good.pins.clone()));
    judge(&mut p, &table, &base, &good, blame::Round::default());
    let audit = &mut p.trace.ledger.audit;
    assert_eq!(audit.elements[0].state, "accepted");
    assert!(audit.elements[0].harmed.is_empty());
    assert_eq!(audit.elements[1].state, "reverted");
    assert_eq!(audit.elements[1].harmed, BTreeSet::from([FIRST]));
    assert_eq!(audit.next_batch(&mut p.trace.decisions, &good.pins), None);
}

#[test]
fn wp522_solo_trial_leaves_a_failed_spelling_for_the_fresh_turn() {
    use slip_reduce::ladder::{Piece, Proposal};
    let (mut p, table, mut base) = split();
    let place = site(b"/other", 5, 6);
    let mut proposals = Proposals::default();
    proposals.add(Proposal {
        site: place.clone(),
        rungs: [b'a', b'b']
            .into_iter()
            .map(|c| (0, Rung::replace(vec![Piece::Literal(vec![c])])))
            .collect(),
        subjects: vec![HELD],
        unit: vec![],
    });
    p.ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
    let live = BTreeSet::new();
    let first = p.ladders.sites[&place].chosen().clone();
    let choice =
        ledger::Identities::new(&p.ladders, &table, &live).choice(&p.ladders, &place, &first);
    base.chosen.insert(choice.site.clone(), choice.write);
    p.trace
        .ledger
        .refuted
        .insert(choice, ledger::Refutation { verify_round: 3, quality: ledger::Quality::Vote });
    assert!(p.reserve_half(&base.pins, &blame::Round::default()));
    p.trace.ledger.previous = Some(base);
    p.read_ledger(&table, &live, None, None, 4).unwrap();
    assert_eq!(p.ladders.sites[&place].chosen(), &first);
    assert_eq!(p.trace.ledger.audit.pending, [1]);
    p.trace.decisions.schedule.observed();
    p.skip_known(&table, &live, std::iter::once(&place));
    assert_ne!(p.ladders.sites[&place].chosen(), &first);
}

#[test]
fn wp522_nested_splits_preserve_fifo_and_a_fresh_turn_after_two_batches() {
    let mut schedule = schedule::Schedule::default();
    schedule.rollback();
    schedule.enqueue(2, &[0, 1], None);
    schedule.enqueue(2, &[2, 3], None);
    schedule.observed(); // J3, restored image
    for (pass, expected) in [(4, vec![0, 1]), (6, vec![2, 3])] {
        assert!(schedule.due());
        let group = schedule.pop().unwrap();
        assert_eq!(group.ids, expected);
        schedule.dispatch(group);
        schedule.observed();
        schedule.rollback();
        for id in expected {
            schedule.enqueue(pass, &[id], None);
        }
        schedule.observed(); // rollback of the nested split
    }
    // Both original halves were reached before any descendants. Even
    // if every fresh turn splits, it cannot overtake an older reservation.
    assert!(!schedule.due());
    let queued = schedule.report(7, false).unwrap();
    assert_eq!(queued.as_array().unwrap()[0].get("scheduled_pass"), Some(&json_u64(9)));
    schedule.observed(); // J8, a fresh pin trial
    schedule.rollback();
    schedule.enqueue(8, &[4], None);
    schedule.enqueue(8, &[5], None);
    schedule.observed(); // J9
    let report = schedule.report(9, false).unwrap();
    let waiting = report.as_array().unwrap();
    assert_eq!(waiting[0].get("latest_pass"), Some(&json_u64(10)));
    assert_eq!(waiting[1].get("latest_pass"), Some(&json_u64(12)));
    for id in [0, 1] {
        assert!(schedule.due());
        let group = schedule.pop().unwrap();
        assert_eq!(group.ids, [id]);
        schedule.dispatch(group);
        schedule.observed();
    }
    assert!(!schedule.due());
    assert_eq!(schedule.pop().unwrap().ids, [2]);
}

#[test]
fn wp522_neighbour_exposed_by_the_first_half_waits_for_its_sibling() {
    let (mut p, table, base) = split();
    let neighbour = site(b"/reader", 7, 8);
    assert!(p.reserve_half(&base.pins, &blame::Round::default()));
    p.trace.ledger.audit.elements[1].signals.helped.insert(THIRD);
    let mut first = image(4, &[HELD, B]);
    first.rejected.insert(FIRST);
    let mut blame = blame::Round::default();
    blame.first.insert(FIRST, blame::Target::Unedited(neighbour.clone()));
    blame.binding(neighbour.clone(), false);
    judge(&mut p, &table, &base, &first, blame);
    assert!(p.trace.replacement.is_none());
    // The first half broke the reader. A repair at the neighbour now
    // has evidence, but its own change must not join the second half.
    assert!(p.reserve_half(&first.pins, &blame::Round::default()));
    assert_eq!(p.trace.ledger.audit.pending, [0]);
    let mut both = image(5, &[HELD, A, PEER, B]);
    both.rejected.insert(FIRST);
    judge(&mut p, &table, &first, &both, blame::Round::default());
    assert!(!p.reserve_half(&both.pins, &blame::Round::default()));
    let audit = &mut p.trace.ledger.audit;
    let repair = propose(audit, &table, &p.ladders, 5, neighbour, Digest([8; 32]));
    assert_eq!(audit.pending, [repair]);
    assert_eq!(audit.elements[repair].cause, Some(1));
    assert_eq!(audit.elements[1].harmed, BTreeSet::from([FIRST]));
    assert!(audit.elements[0].harmed.is_empty());
}

#[test]
fn wp522_spent_wrap_cannot_introduce_a_forwarder_during_an_isolated_trial() {
    use slip_model::migrate::MigrateRule;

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
    assert_eq!(previous.trials.active_writes().next(), Some((&at, "wrap")));
    let before = previous.ladders.sites.clone();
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
    assert_eq!(retry.trials.active_writes().collect::<Vec<_>>(), [(&at, "wrap"); 2]);
    assert_eq!(retry.ladders.sites, before);
    assert_eq!(retry.trace.ledger.audit.pending, [1]);
    // The next fresh comparison can now request the forwarder.
    retry.trace.decisions.schedule.observed();
    let mut failures = BTreeMap::from([(at.clone(), "diagnostic")]);
    assert!(retry.trials.rejected_trials(&mut retry.ladders, &mut failures, &mut retry.pins,));
    assert!(retry.step(&failures, 4, false, &live, Some(cx)));
    assert_eq!(retry.trials.active_writes().next(), Some((&at, "forwarder")));
}

fn deferred_solo() -> Projection {
    let (table, ladders) = fixture();
    let mut p = Projection { ladders, ..Projection::default() };
    let audit = &mut p.trace.ledger.audit;
    let mut before = image(1, &[HELD]);
    before.accepted.extend([FIRST, SECOND]);
    let mut after = image(2, &[HELD, A, PEER, B]);
    after.rejected.extend([FIRST, SECOND]);
    propose(audit, &table, &p.ladders, 1, at(1), A);
    propose(audit, &table, &p.ladders, 1, at(2), B);
    let mut blame = blame::Round::default();
    blame.first.insert(FIRST, blame::Target::Unedited(neighbour()));
    blame.first.insert(SECOND, blame::Target::Unedited(at(3)));
    audit.measure(Some(&before), &after, &mut blame, &p.ladders, &table);
    let released = audit
        .decide(&mut p.trace.decisions, after.verify_round, &after.pins, &blame, &p.ladders)
        .unwrap();
    assert_eq!(released, BTreeSet::from([HELD, B]));
    // No WP-522 group: the retry comes from the WP-510 deferred set.
    assert!(p.trace.decisions.schedule(2, false).is_none());
    p.trace.replacement = audit.next_batch(&mut p.trace.decisions, &released);
    assert!(p.trace.replacement.is_some());
    assert_eq!(audit.pending, [0]);
    p
}

#[test]
fn wp522_ordinary_solo_checkpoint_starts_at_the_deferring_judgment() {
    let p = deferred_solo();
    assert!(p.trace.decisions.isolated());
    let rows = p.trace.decisions.schedule(2, false).expect("running solo has a row");
    let [row] = rows.as_array().unwrap() else { panic!("{rows:?}") };
    assert_eq!(row.get("elements"), Some(&Value::Array(vec![json_u64(0)])));
    assert_eq!(row.get("split_pass"), Some(&json_u64(2)));
    assert_eq!(row.get("scheduled_pass"), Some(&json_u64(3)));
    assert_eq!(row.get("latest_pass"), Some(&json_u64(4)));
    assert_eq!(row.get("reason"), Some(&Value::Str("deferred".into())));
}

#[test]
fn wp522_ordinary_costly_solo_gets_no_second_deferral() {
    let mut p = deferred_solo();
    let (table, _) = fixture();
    let mut base = image(2, &[HELD, B]);
    base.accepted.insert(FIRST);
    let mut retry = image(3, &[HELD, A, PEER, B]);
    assert_eq!(p.trace.replacement.take(), Some(retry.pins.clone()));
    retry.rejected.insert(FIRST);
    let mut blame = blame::Round::default();
    blame.first.insert(FIRST, blame::Target::Unedited(neighbour()));
    judge(&mut p, &table, &base, &retry, blame);
    let audit = &mut p.trace.ledger.audit;
    let solo = &audit.elements[0];
    assert_eq!(solo.harmed, BTreeSet::from([FIRST]));
    assert!(solo.signals.helped.is_empty());
    assert_eq!(solo.state, "accepted");
    assert_eq!(solo.reapplied, 1);
    assert!(p.trace.replacement.is_none());
    assert!(p.trace.decisions.schedule(3, false).is_none());
    assert!(audit.next_batch(&mut p.trace.decisions, &base.pins).is_none());
}

#[test]
fn wp522_ordinary_solo_retry_cannot_introduce_a_forwarder() {
    use slip_model::migrate::MigrateRule;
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
    assert_eq!(previous.trials.active_writes().next(), Some((&at, "wrap")));
    let before = previous.ladders.sites.clone();
    previous.trace.cursor.spend(&at, "wrap");
    previous.remember_writes();
    let mut queued = deferred_solo();
    queued.trace.cursor = previous.trace.cursor;
    queued.trace.ledger.refuted = previous.trace.ledger.refuted;
    let (mut retry, _, _, _) = physical_tests::wrap_and_forwarder();
    retry.resume(queued.trace);
    retry.read_ledger(&table, &live, None, None, 3).unwrap();
    retry.replay_writes(cx, &live);
    let writes: Vec<_> = retry.trials.active_writes().map(|(_, k)| k).collect();
    assert_eq!(writes, ["wrap"; 2]);
    assert_eq!(retry.ladders.sites, before);
    assert_eq!(retry.trace.ledger.audit.pending, [0]);
}

#[test]
fn wp522_missing_verdict_preserves_the_first_reservation() {
    let (mut p, _, base) = split();
    let mut blame = blame::Round::default();
    blame.no_verdict.insert(SECOND);
    assert!(!p.reserve_half(&base.pins, &blame));
    assert!(p.trace.replacement.is_none());
    assert!(p.trace.ledger.audit.pending.is_empty());
    blame.no_verdict.clear();
    assert!(p.reserve_half(&base.pins, &blame));
    assert_eq!(p.trace.ledger.audit.pending, [1]);
}

#[test]
fn wp522_costly_half_returns_as_a_singleton_from_the_original_split() {
    let (mut p, table, mut base) = split();
    assert!(p.reserve_half(&base.pins, &blame::Round::default()));
    let mut costly = image(4, &[HELD, B]);
    costly.rejected.insert(FIRST);
    let mut blame = blame::Round::default();
    blame.first.insert(FIRST, blame::Target::Unedited(site(b"/reader", 7, 8)));
    judge(&mut p, &table, &base, &costly, blame);
    assert_eq!(p.trace.replacement.take(), Some(base.pins.clone()));
    let schedule = p.trace.decisions.schedule(4, false).unwrap();
    let [_, retry] = schedule.as_array().unwrap() else { panic!() };
    assert_eq!(retry.get("elements"), Some(&Value::Array(vec![json_u64(1)])));
    assert_eq!(retry.get("reason"), Some(&Value::Str("deferred".into())));
    assert_eq!(retry.get("split_pass"), Some(&json_u64(2)));
    base.verify_round = 5;
    judge(&mut p, &table, &costly, &base, blame::Round::default());
    assert!(p.reserve_half(&base.pins, &blame::Round::default()));
    let sibling = image(6, &[HELD, A, PEER]);
    judge(&mut p, &table, &base, &sibling, blame::Round::default());
    assert!(!p.reserve_half(&sibling.pins, &blame::Round::default()));
    // The fresh turn has no new repair. The deferred element alone
    // gets that unused comparison before another fresh choice.
    let audit = &mut p.trace.ledger.audit;
    assert!(audit.next_batch(&mut p.trace.decisions, &sibling.pins).is_some());
    assert!(p.trace.decisions.isolated());
    assert_eq!(audit.pending, [1]);
    let retry = image(7, &[HELD, A, PEER, B]);
    judge(&mut p, &table, &sibling, &retry, blame::Round::default());
    assert_eq!(p.trace.ledger.audit.elements[1].state, "accepted");
}

#[test]
fn wp522_unselected_pair_waits_for_the_fresh_turn() {
    use slip_model::migrate::MigrateRule;
    use slip_reduce::ladder::{Piece, Proposal};
    let (mut p, table, base) = split();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let at = site(b"/directive", 16, 22);
    let live = BTreeSet::new();
    let mut proposals = Proposals::default();
    proposals.add(Proposal {
        site: at.clone(),
        rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
        subjects: vec![HELD],
        unit: vec![],
    });
    p.ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
    let ids = ledger::Identities::new(&p.ladders, &table, &live);
    let choice = ids.choice(&p.ladders, &at, p.ladders.sites[&at].chosen());
    p.trace
        .ledger
        .refuted
        .insert(choice, ledger::Refutation { verify_round: 3, quality: ledger::Quality::Vote });
    p.splits.entry(at.clone()).or_default().insert(blame::directives::Split {
        end: 23,
        key: HELD,
        path: rule.from.clone(),
    });
    p.remember_pairs(cx, &live, 3);
    p.skip_known(&table, &live, std::iter::once(&at));
    assert!(p.reserve_half(&base.pins, &blame::Round::default()));
    p.trace.ledger.previous = Some(base);
    let next_map = p.ladders.clone();
    p.replay_writes(cx, &live);
    assert!(p.paired.is_empty());
    assert_eq!(p.trace.ledger.audit.pending, [1]);
    assert!(
        p.ladders.sites.iter().all(|(at, l)| !matches!(at, Site::Insert(_)) || l.number() == 0)
    );
    p.trace.decisions.schedule.observed();
    p.ladders = next_map;
    p.replay_writes(cx, &live);
    assert_eq!(p.paired.len(), 1);
}
