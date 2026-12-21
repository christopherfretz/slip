use super::*;

fn request(n: u64) -> Site {
    site(b"/reader", 10 * n, 10 * n + 1)
}

fn at(place: &Site) -> blame::Round {
    let mut result = blame::Round::default();
    result.repair_vote(place, &BTreeSet::from([THIRD]));
    result
}

fn control(run: &mut Run, place: &Site) {
    let ledger = &mut run.p.trace.ledger;
    let base = ledger.previous.as_mut().unwrap();
    base.accepted.remove(&THIRD);
    base.rejected.insert(THIRD);
    let origin = Origin::of(&Source::Site(place.clone()), &run.p.ladders);
    ledger.audit.signals.insert((1, origin), at(place).sites.remove(place).unwrap());
}

#[test]
fn wp534_helpful_directive_gets_the_first_isolated_trial_before_an_unproven_sibling() {
    let (mut run, slots) = pairs(3, false);
    let useful = request(2);
    control(&mut run, &useful);
    // The reader of all three directives still fails. Only the middle
    // insertion gained a refutation. The last cleared its own requester.
    let (_, more) = run.judge_votes(&[THIRD], None, &[], at(&slots[1]));
    assert!(more);
    assert!(run.writes().is_empty());
    assert_eq!(run.elements()[1].state, "refuted");
    assert_eq!(run.elements()[1].harmed, BTreeSet::from([THIRD]));
    assert!(run.elements()[0].signals.helped.is_empty());
    assert_eq!(run.elements()[2].signals.helped, BTreeSet::from([THIRD]));
    assert!(run.judge_votes(&[THIRD], None, &[], at(&useful)).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [2]);
    assert_eq!(run.writes().keys().collect::<Vec<_>>(), [&slots[2]]);
    assert!(run.judge(&[THIRD]).1);
    assert_eq!(run.elements()[2].state, "accepted");
    assert_eq!(run.elements()[2].reapplied, 1);
    assert_eq!(run.p.trace.ledger.audit.pending, [0]);
    assert!(!run.judge(&[]).1);
    assert!(!run.writes().contains_key(&slots[1]));
}

#[test]
fn wp534_previously_accepted_reader_becomes_harm_in_the_isolated_trial() {
    let (run, _) = pairs(1, false);
    twin(run.p, run.table, "directive_pair", 1, true);
}
