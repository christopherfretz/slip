//! Review probes: identity collisions and order for keyless accepted elements.
use super::*;

// A retarget and a keyless file withdrawal that names the same reader are
// two identities. Both survive a carry; retiring the retarget's write by a
// committed reset withdraws the retarget only.
#[test]
fn zz_review_retarget_and_keyless_withdrawal_are_distinct() {
    let (mut p, table, at) = nomination();
    let w = p.trace.ledger.audit.withdrawal(2, &BTreeSet::from([READER]), BTreeSet::new());
    accept(&mut p, &table);
    p.withdrawal
        .events
        .push(json_obj(vec![("element", json_u64(w as u64)), ("verify_round", json_u64(2))]));
    let mut next = Projection::default();
    next.withdrawal = p.withdrawal.clone();
    next.resume(p.trace);
    carry(&mut next, &table);
    let e = &next.trace.ledger.audit.elements;
    assert_eq!((e[0].state, e[1].state), ("accepted", "accepted"));
    assert_eq!(e[0].reapplied, 1);
    assert_eq!(next.ladders.sites[&at].chosen(), &write(b"::acme"));
    let before = next.ladders.clone();
    next.ladders.undo(&at);
    next.retire_reset(&before);
    let e = &next.trace.ledger.audit.elements;
    assert_eq!((e[0].state, e[1].state), ("withdrawn", "accepted"));
    // The withdrawn retarget cannot come back from the older frame.
    next.ladders = before;
    carry(&mut next, &table);
    assert!(!next.ladders.sites.contains_key(&at));
    assert_eq!(next.trace.ledger.audit.elements[1].state, "accepted");
}

// Carrying twice on the same projection is idempotent: the second carry
// neither loses the write nor double-installs it.
#[test]
fn zz_review_carry_twice_is_stable() {
    let (p, table, at) = nomination();
    let mut next = Projection::default();
    next.resume(p.trace);
    carry(&mut next, &table);
    carry(&mut next, &table);
    let e = &next.trace.ledger.audit.elements[0];
    assert_eq!(e.state, "accepted");
    assert_eq!(e.reapplied, 2);
    assert_eq!(next.ladders.sites[&at].chosen(), &write(b"::acme"));
    assert_eq!(next.ladders.nominations.len(), 1);
}
