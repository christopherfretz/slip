//! A retry can settle an atomic choice after its projection wins a tie.
use super::*;
use ledger::Quality::{self, Follow, Root, Vote};
use slip_reduce::ladder::{Piece, Proposal};

const KEY: Digest = Digest([14; 32]);
const DECL: Digest = Digest([15; 32]);
const FAMILY: Digest = Digest([16; 32]);
const OTHER: Digest = Digest([17; 32]);

fn member(i: u64) -> Site {
    site(b"/file", 7 + 2 * i, 8 + 2 * i)
}

fn atomic(writes: &[u8]) -> Projection {
    let mut sweep = Sweep::default();
    for (i, &byte) in writes.iter().enumerate() {
        sweep.proposals.add(Proposal {
            site: member(i as u64),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(vec![byte])]))],
            subjects: vec![if i == 0 { KEY } else { DECL }],
            unit: vec![member(0)],
        });
    }
    let p = sweep.finish(&Offers::default(), &ContestTally::default());
    let unit = p.ladders.sites[&member(0)].unit.unwrap();
    assert_eq!(p.ladders.units[&unit].len(), writes.len());
    assert_ne!(p.ladders.sites[&member(0)].chosen(), &Rung::Base);
    p
}

fn failure(at: Site, quality: Quality) -> blame::Round {
    let mut blame = blame::Round::default();
    if quality == Vote {
        blame.binding(at, true);
    } else {
        blame.failures.insert(at.clone(), "diagnostic");
        blame.sites.entry(at).or_default().first = Some(quality == Root);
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
        &publication::Verdict {
            verify_round: round,
            checked: true,
            ..publication::Verdict::default()
        },
        &BTreeSet::new(),
        &mut blame,
        KEY,
    );
    p.save_best(&BTreeSet::new(), &blame, table, live);
    if round == 1 && blame.sites[&member(0)].quality() == Follow {
        assert!(p.prepare_retries(&mut blame, table, live));
        assert!(!blame.failures.contains_key(&member(0)));
    }
}

fn select(mut p: Projection, table: &Physical) -> Option<BTreeSet<Digest>> {
    p.select_at_limit(&BTreeSet::new(), table);
    assert_eq!(p.trace.terminal, Some(1));
    p.trace.replacement
}

#[test]
fn wp510_atomic_terminal_uses_a_later_direct_refutation() {
    let table = Physical::default();
    let live = BTreeSet::from([KEY]);
    for (first, retry, pin) in [
        (Root, None, true),
        (Follow, None, false),
        (Follow, Some(Follow), false),
        (Follow, Some(Vote), true),
        (Follow, Some(Root), true),
    ] {
        let mut p = atomic(b"x");
        p.survey.deliveries.insert(member(0), BTreeSet::from([(b"/file".to_vec(), 0, KEY)]));
        judge(&mut p, failure(member(0), first), &table, &live);
        if let Some(quality) = retry {
            let mut later = failure(member(0), quality);
            if quality == Root {
                // The vote ties the saved score. The root loses outright.
                later.units.insert(OTHER, "diagnostic");
            }
            judge(&mut p, later, &table, &live);
        }
        assert_eq!(select(p, &table), pin.then(|| live.clone()), "{first:?} then {retry:?}");
    }
}

#[test]
fn wp510_atomic_terminal_matches_the_write_peers_and_context() {
    let table = Physical::default();
    let live = BTreeSet::from([KEY, DECL]);
    for (writes, current) in
        [(b"zy", live.clone()), (b"xz", live.clone()), (b"xy", BTreeSet::from([DECL]))]
    {
        let mut p = atomic(b"xy");
        p.survey.deliveries.insert(member(1), BTreeSet::from([(b"/file".to_vec(), 0, DECL)]));
        judge(&mut p, failure(member(0), Follow), &table, &live);
        p.ladders = atomic(writes).ladders;
        judge(&mut p, failure(member(0), Vote), &table, &current);
        assert_eq!(select(p, &table), None, "{writes:?} with {current:?}");
    }
}

#[test]
fn wp510_atomic_terminal_needs_a_complete_judgment_at_the_same_site() {
    let table = Physical::default();
    let live = BTreeSet::from([KEY, DECL]);
    // Same write, peer set and context at both sites.
    for i in [0, 1] {
        let mut p = atomic(b"xx");
        p.survey.deliveries.insert(member(1), BTreeSet::from([(b"/file".to_vec(), 0, DECL)]));
        judge(&mut p, failure(member(0), Follow), &table, &live);
        let mut later = failure(member(i), Vote);
        if i == 0 {
            later.no_verdict.insert(OTHER);
        }
        judge(&mut p, later, &table, &live);
        assert_eq!(select(p, &table), None, "vote at member {i}");
    }
}

#[test]
fn wp510_atomic_terminal_uses_only_the_saved_declarations_and_closure() {
    let mut table = Physical::default();
    table.tie(DECL, FAMILY);
    // An inactive delivery must not pull its live neighbour into the pin.
    let inactive = Digest([18; 32]);
    table.tie(inactive, OTHER);
    let mut later = Physical::default();
    later.tie(DECL, OTHER);
    let live = BTreeSet::from([KEY, DECL, FAMILY, OTHER]);
    for delivers in [false, true] {
        let mut p = atomic(b"xy");
        if delivers {
            p.survey.deliveries.insert(
                member(1),
                BTreeSet::from([(b"/file".to_vec(), 0, DECL), (b"/file".to_vec(), 1, inactive)]),
            );
        }
        judge(&mut p, failure(member(0), Follow), &table, &live);
        p.survey.deliveries.insert(member(1), BTreeSet::from([(b"/file".to_vec(), 0, OTHER)]));
        judge(&mut p, failure(member(0), Vote), &later, &live);
        assert_eq!(select(p, &later), delivers.then(|| BTreeSet::from([DECL, FAMILY])));
    }
}

#[test]
fn wp510_restoring_the_baseline_restores_the_shared_hold_and_its_origin() {
    let mut p = atomic(b"x");
    let at = member(0);
    p.held.insert(OTHER, Hold::shared(&at, DECL));
    judge(&mut p, failure(at.clone(), Root), &Physical::default(), &BTreeSet::from([KEY]));
    p.held.clear();
    p.held.insert(FAMILY, Hold::shared(&member(1), KEY));
    assert!(p.select_best(&BTreeSet::new()));
    assert_eq!(p.held.len(), 1);
    let restored = &p.held[&OTHER];
    assert_eq!(restored.site, at);
    assert_eq!(restored.pin, Some(DECL));
    assert_eq!(restored.reason, "shared_write");
}
