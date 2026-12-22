//! WP-522. A provisional retry still pending from an
//! earlier comparison must not join an isolated half trial in place of
//! the spelling the baseline judged. Outside an isolated trial the
//! pending choice stays due (WP-510).
use super::*;
use slip_reduce::ladder::{Piece, Proposal};

/// Ladder [a, b, c] at one site. `a` has a provisional (follow)
/// refutation and its retry is still pending; the baseline judged `b`.
fn pending_before_judged(isolated: bool) -> (Projection, Rung, Rung) {
    let (mut p, table) = wp522::split_rejecting(&[FIRST, SECOND, THIRD]);
    // The rollback dispatches the half immediately. On a fresh turn
    // the scheduled trial has already been observed.
    if !isolated {
        p.trace.decisions.schedule.observed();
    }
    assert_eq!(p.trace.decisions.isolated(), isolated);
    let place = site(b"/other", 5, 6);
    let mut proposals = Proposals::default();
    proposals.add(Proposal {
        site: place.clone(),
        rungs: [b'a', b'b', b'c']
            .into_iter()
            .map(|c| (0, Rung::replace(vec![Piece::Literal(vec![c])])))
            .collect(),
        subjects: vec![HELD],
        unit: vec![],
    });
    p.ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
    let live = BTreeSet::new();
    let rungs: Vec<Rung> = p.ladders.sites[&place].rungs().iter().map(|(_, r)| r.clone()).collect();
    let ids = ledger::Identities::new(&p.ladders, &table, &live);
    let a = ids.choice(&p.ladders, &place, &rungs[0]);
    let b = ids.choice(&p.ladders, &place, &rungs[1]);
    p.trace.ledger.previous.as_mut().unwrap().chosen.insert(b.site.clone(), b.write);
    p.trace.ledger.refuted.insert(
        a.clone(),
        ledger::Refutation { verify_round: 1, quality: ledger::Quality::Follow },
    );
    p.trace
        .ledger
        .refuted
        .insert(b, ledger::Refutation { verify_round: 3, quality: ledger::Quality::Vote });
    p.trace.cursor.pending_retries.insert(a);
    p.read_ledger(&table, &live, None, None, 4).unwrap();
    let chosen = p.ladders.sites[&place].chosen().clone();
    (p, chosen, rungs[1].clone())
}

#[test]
fn wp522_isolated_trial_keeps_the_judged_spelling_over_a_pending_retry() {
    let (_, chosen, judged) = pending_before_judged(true);
    assert_eq!(
        chosen, judged,
        "isolated half trial carries the pending provisional retry instead of the baseline's judged spelling"
    );
}

#[test]
fn wp522_pending_retry_stays_due_outside_an_isolated_trial() {
    let (p, chosen, judged) = pending_before_judged(false);
    assert!(!p.trace.decisions.isolated());
    assert_ne!(chosen, judged, "WP-510: the pending choice remains due on a fresh turn");
    assert_eq!(chosen, Rung::replace(vec![Piece::Literal(vec![b'a'])]));
}
