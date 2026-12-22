use super::*;
use slip_reduce::ladder::{Piece, Proposal};

const ENTITY: Digest = Digest([1; 32]);

fn at(lo: u64) -> Site {
    site(b"/src/n.cpp", lo, lo + 6)
}

fn projection() -> Projection {
    let mut pass = Sweep::default();
    let write = |text: &[u8]| Rung::replace(vec![Piece::Literal(text.to_vec())]);
    pass.proposals.add(Proposal {
        site: at(10),
        rungs: vec![(0, write(b"acme")), (1, write(b"::acme"))],
        subjects: vec![ENTITY],
        unit: vec![],
    });
    pass.finish(&Offers::default(), &ContestTally::default())
}

/// A rejected trial leaves nothing of its choices to the next one.
#[test]
fn wp584_restoring_a_frame_undoes_the_trial() {
    let mut p = projection();
    p.checked_slots.insert(at(10), SiteAnswer::Confirmed);
    let frame = Frame::capture(&p);
    let first = p.ladders.clone();
    assert!(p.ladders.advance(&at(10)));
    p.paired.insert(at(10));
    p.guards.insert(at(10), (ENTITY, "guard".into()));
    p.splits.insert(at(10), BTreeSet::new());
    p.nominations.insert(at(10), BTreeSet::new());
    p.withdrawal.entities.insert(ENTITY);
    p.pins.insert(ENTITY);
    p.checked_slots.insert(at(10), SiteAnswer::Refuted);
    p.last_round = 7;
    frame.restore(&mut p);
    assert_eq!(p.ladders, first);
    assert_eq!(p.checked_slots, BTreeMap::from([(at(10), SiteAnswer::Confirmed)]));
    assert!(p.paired.is_empty() && p.guards.is_empty() && p.splits.is_empty());
    assert!(p.nominations.is_empty() && p.withdrawal.entities.is_empty() && p.pins.is_empty());
    assert_eq!(p.last_round, 7, "no trial owns the record of the run");
}

/// The site of a step has the same id in every projection.
#[test]
fn wp584_a_step_id_does_not_change_with_the_choice() {
    let mut p = projection();
    let [_, second] = [0, 1].map(|i| p.ladders.sites[&at(10)].rungs()[i].1.clone());
    let before = proposals::site_id(&p.ladders, &at(10), &second);
    assert!(p.ladders.retry(&at(10), &second));
    assert_eq!(p.ladders.sites[&at(10)].chosen(), &second);
    assert_eq!(proposals::site_id(&p.ladders, &at(10), &second), before);
}
