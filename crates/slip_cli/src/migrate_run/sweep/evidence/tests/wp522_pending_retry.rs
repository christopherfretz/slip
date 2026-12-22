//! WP-522. A provisional retry still pending from an
//! earlier comparison must not join an isolated half trial in place of
//! the spelling the baseline judged. Outside an isolated trial the
//! pending choice stays due (WP-510).
use super::*;
use slip_reduce::ladder::{Piece, Proposal};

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
    let audit = &mut p.trace.ledger.audit;
    let mut blame = blame::Round::default();
    audit.measure(Some(&batch), &before, &mut blame, &p.ladders, &table);
    p.trace.replacement =
        audit.decide(&mut p.trace.decisions, before.verify_round, &before.pins, &blame, &p.ladders);
    (p, table, before)
}

/// Ladder [a, b, c] at one site. `a` has a provisional (follow)
/// refutation and its retry is still pending; the baseline judged `b`.
fn pending_before_judged(isolated: bool) -> (Projection, Rung, Rung) {
    let (mut p, table, mut base) = split();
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
    base.chosen.insert(b.site.clone(), b.write.clone());
    p.trace.ledger.refuted.insert(
        a.clone(),
        ledger::Refutation { verify_round: 1, quality: ledger::Quality::Follow },
    );
    p.trace
        .ledger
        .refuted
        .insert(b, ledger::Refutation { verify_round: 3, quality: ledger::Quality::Vote });
    p.trace.cursor.pending_retries.insert(a);
    if isolated {
        assert!(p.reserve_half(&base.pins, &blame::Round::default()));
        assert!(p.trace.decisions.isolated());
    }
    p.trace.ledger.previous = Some(base);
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
