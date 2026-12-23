use super::*;
use slip_model::edits::Side;
use slip_reduce::ladder::{Insertion, Piece, Proposal};
use slip_refactor::relocate::requalify::PAIR_ORDER;
use std::collections::VecDeque;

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

/// A step that no image can take is left out with its reason. The site's
/// next step takes its place, and the other sites' steps are all offered.
#[test]
fn wp584_an_unavailable_step_does_not_hold_up_the_others() {
    let sites = [vec![10, 11], vec![20], vec![30, 31], vec![40]].map(VecDeque::from).to_vec();
    let mut asked = 0;
    let (taken, left) = proposals::fit(sites, |steps| {
        asked += 1;
        let bad = steps.iter().find(|s| [10, 40].contains(*s));
        Ok(bad.map(|s| format!("overlap at {s}")))
    })
    .unwrap();
    assert_eq!(taken, [11, 20, 30]);
    assert_eq!(left, [(10, "overlap at 10".into()), (40, "overlap at 40".into())]);
    assert!(asked > 1);
}

/// All steps are asked about at once, and a site without one is no error.
#[test]
fn wp584_steps_that_fit_take_one_question() {
    let sites = [vec![10, 11], vec![], vec![20]].map(VecDeque::from).to_vec();
    let mut asked = 0;
    let fits = proposals::fit(sites, |_| {
        asked += 1;
        Ok(None)
    });
    let (taken, left) = fits.unwrap();
    assert_eq!((taken, left.len(), asked), (vec![10, 20], 0, 1));
}

/// The original text is a step for the target of a using-directive and for the
/// slot of its companion. A wrap that opens or closes at the same byte writes
/// half of a pair of braces, and leaving one half out is no step.
#[test]
fn wp603_a_wrap_beside_a_directive_is_not_its_companion() {
    let path = b"/src/n.cpp".to_vec();
    let mut table = Physical::default();
    let target = BTreeSet::from([(16, 22, ENTITY, false)]);
    table.directives.insert(path.clone(), BTreeMap::from([((0, 23), target)]));
    let slot = |at, (side, rank)| {
        proposals::directive(
            &table,
            &Site::Insert(Insertion { path: path.clone(), at, side, rank }),
        )
    };
    assert!(proposals::directive(&table, &at(16)));
    assert!(!proposals::directive(&table, &at(23)));
    assert!(slot(23, PAIR_ORDER));
    assert!(!slot(22, PAIR_ORDER));
    assert!(!slot(23, (Side::Before, 0)));
    assert!(!slot(23, (Side::After, 0)));
}
