//! Review probe (round 4): the pending provisional retry skipped by an
//! isolated half trial stays due and is the spelling chosen on the next
//! fresh turn (the coordinator's ruling: "the retry stays due and is
//! judged on the fresh turn").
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

fn ladder(place: &Site) -> Ladders {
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
    proposals.reduce(|_, _| Base { rank: u32::MAX, start: false })
}

fn lit(c: u8) -> Rung {
    Rung::replace(vec![Piece::Literal(vec![c])])
}

/// `judged`: Some(index) records that rung as the baseline's chosen write
/// at the site; None records the site's base (no spelling judged on the path).
fn trial(judged: Option<usize>) -> (Projection, Physical, Site, ledger::Choice) {
    let (mut p, table, mut base) = split();
    let place = site(b"/other", 5, 6);
    p.ladders = ladder(&place);
    let live = BTreeSet::new();
    let rungs: Vec<Rung> = p.ladders.sites[&place].rungs().iter().map(|(_, r)| r.clone()).collect();
    let ids = ledger::Identities::new(&p.ladders, &table, &live);
    let a = ids.choice(&p.ladders, &place, &rungs[0]);
    let b = ids.choice(&p.ladders, &place, &rungs[1]);
    match judged {
        Some(i) => {
            let c = ids.choice(&p.ladders, &place, &rungs[i]);
            base.chosen.insert(c.site.clone(), c.write);
        }
        None => {
            base.chosen.insert(a.site.clone(), ledger::WriteId::Base);
        }
    }
    p.trace.ledger.refuted.insert(
        a.clone(),
        ledger::Refutation { verify_round: 1, quality: ledger::Quality::Follow },
    );
    p.trace
        .ledger
        .refuted
        .insert(b, ledger::Refutation { verify_round: 3, quality: ledger::Quality::Vote });
    if judged.is_none() {
        let c = ids.choice(&p.ladders, &place, &rungs[2]);
        p.trace
            .ledger
            .refuted
            .insert(c, ledger::Refutation { verify_round: 3, quality: ledger::Quality::Vote });
    }
    p.trace.cursor.pending_retries.insert(a.clone());
    assert!(p.reserve_half(&base.pins, &blame::Round::default()));
    assert!(p.trace.decisions.isolated());
    p.trace.ledger.previous = Some(base);
    p.read_ledger(&table, &live, None, None, 4).unwrap();
    (p, table, place, a)
}

#[test]
fn zz_review_skipped_pending_retry_is_chosen_on_the_fresh_turn() {
    let (mut p, table, place, a) = trial(Some(1));
    let live = BTreeSet::new();
    assert_eq!(p.ladders.sites[&place].chosen(), &lit(b'b'), "isolated trial keeps b");
    assert!(
        p.trace.cursor.pending_retries.contains(&a),
        "the isolated trial dropped the pending retry: it is no longer due"
    );
    // The half's comparison is observed; the next comparison is the
    // reserved fresh turn. Its map is replanned (ladders rebuilt).
    p.trace.decisions.schedule.observed();
    assert!(!p.trace.decisions.isolated(), "the next comparison is a fresh turn");
    p.ladders = ladder(&place);
    p.read_ledger(&table, &live, None, None, 5).unwrap();
    assert_eq!(
        p.ladders.sites[&place].chosen(),
        &lit(b'a'),
        "the pending retry is not the fresh turn's spelling"
    );
}

/// The baseline judged the site's base (every spelling refuted when it
/// was judged). The isolated trial must reach that base past the pending
/// retry, not stop at the retry.
#[test]
fn zz_review_isolated_trial_reaches_a_judged_base_past_a_pending_retry() {
    let (p, _, place, _) = trial(None);
    let chosen = p.ladders.sites[&place].chosen().clone();
    assert_eq!(chosen, Rung::Base, "isolated half trial does not keep the baseline's judged base");
}
