// Review probe: the terminal reset of an ATOMIC write unit reads only the
// evidence the saved comparison had when it was saved. A later complete
// judgment that refutes the same choice directly (same context) is not
// consulted, unlike the independent-write case (resets/update_resets).
use super::*;
use ledger::{Identities, Quality, Refutation};
use slip_reduce::ladder::{Piece, Proposal};

fn run(first_direct: bool, later_vote: bool) -> Option<BTreeSet<Digest>> {
    let table = Physical::default();
    let key = Digest([14; 32]);
    let live = BTreeSet::from([key]);
    let pins = BTreeSet::new();
    let at = site(b"/file", 7, 8);
    let mut sweep = Sweep::default();
    sweep.proposals.add(Proposal {
        site: at.clone(),
        rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"x".to_vec())]))],
        subjects: vec![key],
        unit: vec![at.clone()],
    });
    let mut p = sweep.finish(&Offers::default(), &ContestTally::default());
    assert!(p.ladders.sites[&at].unit.is_some(), "atomic unit expected");
    assert_ne!(p.ladders.sites[&at].chosen(), &Rung::Base);
    p.survey.deliveries.insert(at.clone(), BTreeSet::from([(b"/file".to_vec(), 0, key)]));
    let mut blame = blame::Round::default();
    blame.failures.insert(at.clone(), "diagnostic");
    blame.sites.entry(at.clone()).or_default().first = Some(first_direct);
    p.last_round = 1;
    p.observe_judgment(
        1,
        &table,
        &[],
        &live,
        &publication_tests::checked(),
        &publication::Verdict { verify_round: 1, checked: true, ..publication::Verdict::default() },
        &pins,
        &mut blame,
        key,
    );
    p.save_best(&pins, &blame, &table, &live);
    if later_vote {
        // A later complete judgment (which loses the tie) refutes the same
        // write directly in the same context.
        let ids = Identities::new(&p.ladders, &table, &live);
        let chosen = ids.choice(&p.ladders, &at, p.ladders.sites[&at].chosen());
        p.trace.ledger.refuted.insert(chosen, Refutation { verify_round: 2, quality: Quality::Vote });
        p.trace.update_resets();
    }
    p.select_at_limit(&pins, &table);
    p.trace.replacement.clone()
}

#[test]
fn zz_atomic_terminal_reset_reads_later_direct_vote() {
    let key = Digest([14; 32]);
    // Control: direct at save time -> terminal pin of the delivered key.
    assert_eq!(run(true, false), Some(BTreeSet::from([key])), "control");
    // Follow at save time -> no pin (correct: no direct evidence yet).
    assert_eq!(run(false, false), None, "follow only");
    // Follow at save time, later direct vote in the same context: the
    // independent-write rule would now pin; the atomic branch does not.
    assert_eq!(run(false, true), Some(BTreeSet::from([key])), "later direct vote");
}
