use super::*;

const REJECTED: [Digest; 2] = [THIRD, OTHER];

fn votes(place: &Site, counts: [usize; 2]) -> blame::Round {
    let mut result = blame::Round::default();
    let row = result.sites.entry(place.clone()).or_default();
    for (reader, n) in REJECTED.into_iter().zip(counts) {
        if n != 0 {
            row.readers.insert(reader);
            row.counts.insert((reader, blame::Vote::Diagnostic), n);
        }
    }
    result
}

fn both_rejected() -> Run {
    let (mut run, _) = pairs(1, false);
    let place = request(0);
    let ledger = &mut run.p.trace.ledger;
    let base = ledger.previous.as_mut().unwrap();
    base.accepted.clear();
    base.rejected.extend(REJECTED);
    let origin = Origin::of(&Source::Site(place.clone()), &run.p.ladders);
    ledger.audit.signals.insert((1, origin), votes(&place, [1, 1]).sites.remove(&place).unwrap());
    run
}

fn equal_counts(e: &Element) {
    assert_eq!(e.harmed, BTreeSet::from([THIRD]));
    assert_eq!(e.signals.helped, BTreeSet::from([OTHER]));
    assert!(e.grew && !e.progress);
    assert_eq!(e.state, "refuted");
}

#[test]
fn wp534_own_growth_refutes_the_measured_trial_before_rollback() {
    // Isolation also writes the verdict. Inspect the measurement first.
    let mut run = both_rejected();
    let ledger = &mut run.p.trace.ledger;
    let mut current = ledger.previous.clone().unwrap();
    current.verify_round = 2;
    assert!(current.refuted.is_empty());
    ledger.audit.measure(
        ledger.previous.as_ref(),
        &current,
        &mut votes(&request(0), [2, 0]),
        &run.p.ladders,
        &run.table,
    );
    equal_counts(&run.elements()[0]);
}

#[test]
fn wp534_own_growth_spends_the_bundle_element_without_a_replay() {
    let mut run = both_rejected();
    let (row, more) = run.judge_votes(&REJECTED, None, &[], votes(&request(0), [2, 0]));
    assert!(more);
    assert_eq!(row.isolation.unwrap().get("stage").unwrap().as_str(), Some("unattributed"));
    let e = &run.elements()[0];
    equal_counts(e);
    assert_eq!(e.isolation.as_ref().unwrap().state, "direct_or_excess_harm");
    assert_eq!(e.requesters[&e.origin].spent, Some(2));
    assert!(run.writes().is_empty());
    assert!(!run.judge_votes(&REJECTED, None, &[], votes(&request(0), [1, 1])).1);
    assert_eq!(run.elements()[0].reapplied, 0);
}

#[test]
fn wp534_own_growth_refutes_the_isolated_element_even_when_another_reader_improves() {
    let mut run = both_rejected();
    let before = || votes(&request(0), [1, 1]);
    assert!(run.judge_votes(&REJECTED, None, &["unlocated"], before()).1);
    assert!(run.judge_votes(&REJECTED, None, &[], before()).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [0]);
    let (row, _) = run.judge_votes(&REJECTED, None, &[], votes(&request(0), [2, 0]));
    assert_eq!(row.isolation.unwrap().get("stage").unwrap().as_str(), Some("harm"));
    equal_counts(&run.elements()[0]);
    assert_eq!(run.elements()[0].reapplied, 1);
    assert!(run.writes().is_empty());
}

#[test]
fn wp534_second_requester_is_an_own_site_without_a_subject_or_route() {
    let (mut p, table, key) = physical_tests::aliases::queued_alias();
    let extra = request(1);
    let mut proposals = Proposals::default();
    proposals.observe(extra.clone(), &[], Reason::None);
    p.ladders.sites.extend(proposals.reduce(|_, _| Base { rank: 0, start: true }).sites);
    let audit = &mut p.trace.ledger.audit;
    let slot = audit.elements[0].change.clone().unwrap();
    let id = audit.propose_write(
        1,
        &Source::Site(extra.clone()),
        "old_spelling_alias",
        &BTreeSet::from([key]),
        &BTreeSet::from([key]),
        &Value::Null,
        &table,
        &p.ladders,
        Some(&slot),
    );
    assert_eq!(id, 0);
    assert_eq!(audit.elements[id].requesters.len(), 2);
    let mut run = Run::new(p, table);
    control(&mut run, &extra);
    run.judge_votes(&[THIRD], None, &[], votes(&extra, [2, 0]));
    assert_eq!(run.elements()[id].harmed, BTreeSet::from([THIRD]));
}

#[test]
fn wp534_the_cleared_reader_still_counts_as_progress() {
    let mut run = both_rejected();
    run.judge_votes(&[OTHER], None, &[], votes(&request(0), [0, 1]));
    let e = &run.elements()[0];
    assert_eq!(e.signals.helped, BTreeSet::from([THIRD]));
    assert!(e.progress && e.harmed.is_empty());
}

#[test]
fn wp534_lookup_growth_only_harms_the_reader_on_the_route() {
    let mut run = both_rejected();
    let slot = run.elements()[0].change.clone().unwrap();
    let lookup = request(1);
    let mut trial = votes(&lookup, [1, 1]);
    trial.routes.entry(slot).or_default().entry(THIRD).or_default().insert(lookup);
    run.judge_votes(&REJECTED, None, &[], trial);
    assert_eq!(run.elements()[0].harmed, BTreeSet::from([THIRD]));
    assert_eq!(run.elements()[0].signals.helped, BTreeSet::from([OTHER]));
}

#[test]
fn wp534_prior_harm_or_a_preexisting_error_precludes_provisional_progress() {
    for prior_harm in [false, true] {
        let (mut run, _) = pairs(1, false);
        run.extra_live.insert(Digest([1; 32]));
        control(&mut run, &request(0));
        if prior_harm {
            run.p.trace.ledger.audit.elements[0].harmed.insert(THIRD);
        } else {
            control(&mut run, &request(1));
        }
        let mut next = at(&request(1));
        next.failures.insert(request(1), "diagnostic");
        let (row, _) = run.judge_votes(&[THIRD], None, &[], next);
        let audit = &run.p.trace.ledger.audit;
        assert!(audit.elements[0].progress);
        assert!(audit.elements[0].signals.helped.contains(&THIRD));
        assert!(run.p.surfaced(&row, &run.extra_live).is_empty());
        assert!(!audit.provisional(0));
        assert!(audit.advances().as_array().unwrap().is_empty());
    }
}

#[test]
fn wp534_a_retired_provisional_element_cannot_reenter_rollback() {
    for state in ["refuted", "withdrawn"] {
        let (mut run, _) = surfaced_case(&[]);
        let ledger = &mut run.p.trace.ledger;
        ledger.audit.elements[0].state = state;
        assert!(!run.judge(&[THIRD]).1);
        let audit = &run.p.trace.ledger.audit;
        assert!(audit.measured.is_empty());
        assert!(!audit.provisional(0));
        let history = audit.advances();
        let row = &history.as_array().unwrap()[0];
        assert_eq!(row.get("pending"), Some(&Value::Array(vec![])));
        assert_eq!(row.get("count"), Some(&json_u64(1)));
    }
}

#[test]
fn wp534_isolated_comparison_counts_occurrences_across_rewordings() {
    for extra in [false, true] {
        let (mut run, _) = pairs(1, false);
        assert!(run.judge(&[THIRD]).1);
        assert!(run.judge_rows(&[THIRD], None, &["control"]).1);
        assert_eq!(run.p.trace.ledger.audit.pending, [0]);
        let rows: &[&str] = if extra { &["trial", "another wording"] } else { &["trial"] };
        let (row, more) = run.judge_rows(&[THIRD], None, rows);
        assert_eq!(more, extra);
        assert_eq!(row.new_unlocated.contains(&THIRD), extra);
        let stage = if extra { "harm" } else { "accepted" };
        assert_eq!(row.isolation.unwrap().get("stage").unwrap().as_str(), Some(stage));
        assert_eq!(run.elements()[0].state, if extra { "refuted" } else { "accepted" });
    }
}
