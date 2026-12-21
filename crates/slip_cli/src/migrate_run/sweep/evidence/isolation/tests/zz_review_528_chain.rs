//! Review probe: a site refuted again in a wider context, then the later
//! parent leaves the image. Only the later step should be undone.
use super::*;

#[test]
fn zz_review_528_withdrawing_a_later_parent_keeps_the_earlier_step() {
    let (mut run, _alias, at, _pair) = pair_trial();
    let p = &mut run.p;
    let after_first = p.ladders.sites[&at].chosen().clone();
    let (before_first, first_round) = p.trace.predecessors[&at].clone();
    let first = p.trace.required[&at].clone();
    eprintln!(
        "state: required={first:?} predecessor_round={first_round} history={:?} first_changed={}",
        p.history.get(&at),
        before_first != after_first
    );
    // What step_sites (sweep.rs, two sites: `predecessors.entry(..).or_insert`,
    // `required.insert(..)`) records when a later comparison steps the same
    // site again: capture_birth (birth.rs `parents.extend(prior)`) makes the
    // new parent set a superset of the first. Element 99 stands for any
    // element of that later comparison which afterwards leaves the image.
    let second_round = first_round + 5;
    p.history.entry(at.clone()).or_default().push((second_round, 1, "binding"));
    p.trace.predecessors.entry(at.clone()).or_insert((after_first.clone(), second_round));
    let mut wider = first.clone();
    wider.insert(99);
    p.trace.required.insert(at.clone(), wider);
    assert!(p.withdraw_orphans(&run.pins));
    let history = p.history.get(&at).cloned().unwrap_or_default();
    let now = p.ladders.sites[&at].chosen().clone();
    eprintln!(
        "after: history={history:?} back_to_before_first={} still_after_first={}",
        now == before_first,
        now == after_first
    );
    // Rule (4): the site returns to the state it had before the lost element
    // entered (after the first step, whose parents are all still present).
    assert!(
        history.iter().all(|&(r, _, _)| r != second_round),
        "the step taken in the lost context stays in the site history"
    );
    assert!(
        history.iter().any(|&(r, _, _)| r == first_round),
        "the step taken in the surviving context was removed from the history"
    );
    assert_eq!(now, after_first, "the site went back past the surviving parent's step");
}
