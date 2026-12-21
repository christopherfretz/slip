//! Review probe: a WP-510 deferred solo retry (from a non-isolated
//! comparison) replays a spent wrap on a rebuilt map. The brief asks
//! that a solo retry stays isolated from fresh edits; the forwarder
//! is a fresh write (the WP-522 spent-wrap control treats it so).
use super::*;
use slip_model::migrate::MigrateRule;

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
fn zz_review_wp510_solo_retry_cannot_introduce_a_forwarder() {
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
    // Desired (brief: a solo retry stays isolated): no new write. The
    // judged wrap is replayed unchanged (round 1 F1 ruling).
    assert!(!writes.contains(&"forwarder"), "solo retry comparison carries fresh write(s): {writes:?}");
    assert_eq!(writes, ["wrap"; 2]);
}

/// Review probe (round 2): the ordinary deferred solo that is now
/// dispatched through the schedule shows in the checkpoint as a
/// deferred singleton from the judgment that deferred it, and it is
/// marked as its one retry (WP-510: at most one deferred retry).
#[test]
fn zz_review_wp510_solo_retry_checkpoint_row() {
    let p = deferred_solo();
    assert!(p.trace.decisions.isolated());
    let rows = p.trace.decisions.schedule(2, false).expect("running solo has a row");
    let [row] = rows.as_array().unwrap() else { panic!("{rows:?}") };
    assert_eq!(row.get("elements"), Some(&Value::Array(vec![json_u64(0)])));
    assert_eq!(row.get("split_pass"), Some(&json_u64(2)), "{row:?}");
    assert_eq!(row.get("reason"), Some(&Value::Str("deferred".into())), "{row:?}");
}
