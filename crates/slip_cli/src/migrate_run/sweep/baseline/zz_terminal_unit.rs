//! Review probe: a made-unit failure whose evidence at save time is only a
//! follow gets a provisional retry (cursor.rs prepare_retries,
//! retried_units). When the retry judgment refutes the same unit directly
//! (first diagnostic, a root) and ties the saved score, the earlier
//! comparison stays the best baseline. Its terminal pins were computed once
//! at save (baseline.rs terminal_pins, made-unit loop: follow -> continue),
//! so the terminal plan at J takes no pin for the unit: the same class as
//! the atomic-write case (a later direct refutation is forgotten).
use super::*;
use ledger::Quality::{self, Follow, Root, Vote};

const KEY: Digest = Digest([24; 32]);

fn unit_failure(quality: Quality) -> blame::Round {
    let mut blame = blame::Round::default();
    blame.units.insert(KEY, "diagnostic");
    let s = blame.declarations.entry(KEY).or_default();
    if quality == Vote {
        s.vote = true;
    } else {
        s.first = Some(quality == Root);
    }
    blame
}

fn judge(p: &mut Projection, mut blame: blame::Round, table: &Physical, live: &BTreeSet<Digest>) {
    p.last_round += 1;
    let round = p.last_round;
    p.observe_judgment(
        round,
        table,
        &[],
        live,
        &publication_tests::checked(),
        &publication::Verdict { verify_round: round, checked: true, ..publication::Verdict::default() },
        &BTreeSet::new(),
        &mut blame,
        KEY,
    );
    p.save_best(&BTreeSet::new(), &blame, table, live);
    if round == 1 && blame.declarations[&KEY].quality() == Follow {
        // The provisional retry of the unit (the second judgment).
        assert!(p.prepare_retries(&mut blame, table, live));
        assert!(!blame.units.contains_key(&KEY));
    }
}

fn run(first: Quality, retry: Option<Quality>) -> Option<BTreeSet<Digest>> {
    let table = Physical::default();
    let live = BTreeSet::from([KEY]);
    let mut p = Sweep::default().finish(&Offers::default(), &ContestTally::default());
    judge(&mut p, unit_failure(first), &table, &live);
    if let Some(q) = retry {
        judge(&mut p, unit_failure(q), &table, &live);
    }
    p.select_at_limit(&BTreeSet::new(), &table);
    assert_eq!(p.trace.terminal, Some(1), "the first comparison wins the tie");
    p.trace.replacement.clone()
}

#[test]
fn zz_unit_control_root_at_save_pins() {
    assert_eq!(run(Root, None), Some(BTreeSet::from([KEY])));
}

#[test]
fn zz_unit_follow_only_no_pin() {
    assert_eq!(run(Follow, None), None);
}

#[test]
fn zz_unit_follow_then_retry_root_pins() {
    assert_eq!(run(Follow, Some(Root)), Some(BTreeSet::from([KEY])), "later root on the retry");
}

#[test]
fn zz_unit_follow_then_retry_vote_pins() {
    assert_eq!(run(Follow, Some(Vote)), Some(BTreeSet::from([KEY])), "later vote on the retry");
}
