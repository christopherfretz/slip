//! Replay an import with a dependent spelling change that has no element id.
use super::*;

fn bare_cursor_trial() -> (Run, Site, Site, Rung) {
    let (mut run, alias, at, _) = opening();
    run.p.splits.clear();
    // The two overloads spell identically. Restoring just the bytes (or
    // the first available edit) would restore the wrong obligation.
    let spelling =
        |key| Rung::replace(vec![Piece::Spelled { key, text: b"::acme::detail::f".to_vec() }]);
    let second = spelling(KEY);
    let mut offers = Proposals::default();
    offers.add(Proposal {
        site: at.clone(),
        rungs: vec![(1, spelling(Digest([61; 32]))), (2, second.clone())],
        subjects: vec![KEY],
        unit: vec![],
    });
    run.p.ladders.sites.extend(offers.reduce(|_, _| Base { rank: u32::MAX, start: false }).sites);
    assert!(run.p.step(
        &BTreeMap::from([(at.clone(), "spelling")]),
        1,
        false,
        &BTreeSet::from([KEY]),
        None,
    ));
    assert_eq!(run.writes()[&at], second);
    // The failed bundle parks the 2 -> 0 step and removes the import.
    assert!(run.judge_at(&[THIRD], Some(at.clone())).1);
    assert_eq!(run.writes()[&at], second);
    assert!(!run.writes().contains_key(&alias));
    assert_eq!(run.p.history[&at], [(1, 1, "spelling"), (2, 2, "binding")]);
    // A clean control schedules the original import with that bare step.
    assert!(run.judge(&[]).1);
    assert_eq!(run.elements().len(), 1);
    assert_eq!(run.p.trace.ledger.audit.pending, [0]);
    assert!(run.writes().contains_key(&alias));
    assert_eq!(run.p.ladders.sites[&at].chosen(), &Rung::Base);
    assert_eq!(run.p.trace.required[&at], BTreeSet::from([0]));
    (run, alias, at, second)
}

#[test]
fn withdrawn_cursor_is_rejudged_with_the_same_unspent_import() {
    let (mut run, alias, at, second) = bare_cursor_trial();
    let mut expected = run.writes();
    expected.insert(at.clone(), second);
    let mut vote = blame::Round::default();
    vote.first.insert(THIRD, blame::Target::Unedited(at.clone()));
    let (failed, more) = run.judge_votes(&[THIRD], Some(at.clone()), &[], vote);
    assert!(more);
    assert_eq!(failed.isolation.unwrap().get("stage").unwrap().as_str(), Some("dependent_refuted"));
    let [row] = failed.newly_rejected.as_slice() else { panic!("expected one rejected reader") };
    assert_eq!(row.get("withdrawn_site"), Some(&Value::Bool(true)));
    assert_eq!(row.get("elements"), Some(&ids(&[])));
    assert_eq!(run.writes(), expected);
    assert_eq!(run.p.ladders.sites[&at].number(), 2);
    assert_eq!(run.p.history[&at], [(1, 1, "spelling")]);
    assert!(!run.p.trace.required.contains_key(&at));
    assert!(!run.p.trace.predecessors.contains_key(&at));
    assert_eq!(run.p.trace.ledger.audit.pending, [0]);
    assert_eq!(run.p.trace.ledger.audit.spent(), json_u64(0));
    let [parent] = run.elements() else { panic!("expected only the original import") };
    assert_eq!(parent.change.as_ref(), Some(&alias));
    assert_eq!(parent.state, "trial");
    assert!(parent.harmed.is_empty());
    // Only this new comparison can accept the surviving parent.
    assert!(!run.judge(&[]).1);
    assert_eq!(run.elements()[0].state, "accepted");
    assert_eq!(run.elements()[0].reapplied, 1);
    assert_eq!(run.writes(), expected);
}

#[test]
fn clean_cursor_stays_at_base_without_an_extra_comparison() {
    let (mut run, alias, at, _) = bare_cursor_trial();
    let (clean, more) = run.judge(&[]);
    assert!(!more);
    assert_eq!(clean.isolation.unwrap().get("stage").unwrap().as_str(), Some("accepted"));
    assert_eq!(run.elements()[0].state, "accepted");
    assert!(run.writes().contains_key(&alias));
    assert_eq!(run.p.ladders.sites[&at].chosen(), &Rung::Base);
    assert_eq!(run.p.trace.required[&at], BTreeSet::from([0]));
    assert_eq!(run.p.history[&at], [(1, 1, "spelling"), (2, 2, "binding")]);
}

#[test]
fn unlocated_failure_that_survives_the_probe_refutes_the_parent() {
    let (mut run, _, at, second) = bare_cursor_trial();
    assert!(run.judge_rows(&[THIRD], None, &["unlocated"]).1);
    assert_eq!(run.writes()[&at], second);
    assert_eq!(run.elements()[0].state, "trial");
    let (probe, _) = run.judge_rows(&[THIRD], None, &["unlocated"]);
    assert_eq!(probe.isolation.unwrap().get("stage").unwrap().as_str(), Some("harm"));
    assert_eq!(run.elements()[0].state, "refuted");
    assert_eq!(run.elements()[0].harmed, BTreeSet::from([THIRD]));
}
