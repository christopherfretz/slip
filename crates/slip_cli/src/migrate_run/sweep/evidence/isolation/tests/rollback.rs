//! A spelling retained by the rollback has not yet been cleared.
use super::*;

fn fresh_site(run: &mut Run) -> Site {
    spelling(run, 5)
}

fn spelling(run: &mut Run, offset: u64) -> Site {
    let at = site(b"/fresh", offset, offset + 1);
    offer(run, &at, b"abc");
    at
}

fn proposal(at: &Site, bytes: &[u8]) -> slip_reduce::ladder::Proposal {
    use slip_reduce::ladder::{Piece, Proposal};
    Proposal {
        site: at.clone(),
        rungs: bytes.iter().map(|&c| (0, Rung::replace(vec![Piece::Literal(vec![c])]))).collect(),
        subjects: vec![KEY],
        unit: vec![],
    }
}

fn offer(run: &mut Run, at: &Site, bytes: &[u8]) {
    let mut props = Proposals::default();
    props.add(proposal(at, bytes));
    run.p.ladders.sites.extend(props.reduce(|_, _| Base { rank: u32::MAX, start: false }).sites);
}

#[test]
fn wp523_split_keeps_its_own_deadline_when_a_step_survives() {
    for retained in [false, true] {
        let (mut run, _) = pairs(2, false);
        let at = retained.then(|| fresh_site(&mut run));
        assert!(run.judge_at(&[THIRD], at).1);
        assert_eq!(run.round, 2);
        let rows = run.p.trace.decisions.schedule.report(run.round, false).unwrap();
        let [first, second] = rows.as_array().unwrap() else { panic!("{rows:?}") };
        for (row, slot, latest) in [(first, 4, 4), (second, 5, 6)] {
            assert_eq!(row.get("reason").unwrap().as_str(), Some("split"));
            assert_eq!(row.get("split_pass"), Some(&json_u64(2)));
            assert_eq!(row.get("scheduled_pass"), Some(&json_u64(slot)));
            assert_eq!(row.get("latest_pass"), Some(&json_u64(latest + u64::from(retained))));
        }
    }
}

// A new reader and the same reader with an unchanged rejection both
// require a stripped comparison. Neither blames the retained step yet.
#[test]
fn wp523_rollback_replays_the_step_once_against_the_stripped_image() {
    for (reader, harmful) in [(OTHER, true), (THIRD, true), (THIRD, false)] {
        let (mut run, slots) = pairs(2, false);
        let at = fresh_site(&mut run);
        let original = run.writes()[&at].clone();
        assert!(run.judge_at(&[THIRD], Some(at.clone())).1);
        let schedule = run.p.trace.decisions.schedule.report(run.round, false).unwrap();
        let first = &schedule.as_array().unwrap()[0];
        assert_eq!(first.get("latest_pass"), Some(&json_u64(5)));
        let step = run.writes()[&at].clone();
        assert_ne!(original, step);
        let (rollback, more) = run.judge(&[reader]);
        assert!(more);
        let queued = rollback.isolation.unwrap();
        assert_eq!(queued.get("stage").unwrap().as_str(), Some("steps_queued"));
        assert_eq!(queued.get("not_caused"), Some(&keys(&BTreeSet::new())));
        assert_eq!(run.writes().get(&at), Some(&original));
        let e = &run.elements()[2];
        assert_eq!(e.kind, "spelling_step");
        assert_eq!(e.state, "unattributed");
        let evidence = e.isolation.as_ref().unwrap();
        assert_eq!(evidence.round, 3);
        assert_eq!(evidence.uncharged, BTreeSet::from([reader]));
        assert_eq!(evidence.state, "queued");
        assert!(e.harmed.is_empty());
        let (control, more) = run.judge(&[]);
        assert!(more);
        assert_eq!(control.isolation.unwrap().get("stage").unwrap().as_str(), Some("control"));
        for slot in &slots {
            assert!(run.writes().contains_key(slot));
            assert_eq!(run.writes().get(&at), Some(&original));
            assert!(run.judge(&[]).1);
        }
        assert_eq!(run.writes().get(&at), Some(&step));
        let mut rejected = Vec::new();
        if harmful {
            rejected.push(reader);
        }
        let (_, more) = run.judge(&rejected);
        assert_eq!(more, harmful);
        if more {
            assert!(!run.judge(&[]).1);
        }
        assert_eq!(run.round - 1, if harmful { 7 } else { 6 });
        assert!(slots.iter().all(|s| run.writes().contains_key(s)));
        let e = &run.elements()[2];
        assert_eq!(e.reapplied, 1);
        assert_eq!(e.state, if harmful { "refuted" } else { "accepted" });
        assert_eq!(e.harmed, rejected.into_iter().collect());
        assert_eq!(run.writes()[&at], if harmful { original } else { step });
    }
}

#[test]
fn wp523_bundle_step_is_not_evidence_that_the_reader_rejects_without_it() {
    let (mut run, _) = pairs(1, false);
    let at = fresh_site(&mut run);
    let original = run.writes()[&at].clone();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &run.table, rule: &rule };
    run.p.step(&BTreeMap::from([(at.clone(), "binding")]), 1, false, &BTreeSet::new(), Some(cx));
    assert_ne!(run.writes()[&at], original);
    assert!(run.judge(&[THIRD]).1);
    let (rollback, more) = run.judge(&[THIRD]);
    assert!(more);
    assert_eq!(rollback.isolation.unwrap().get("not_caused"), Some(&keys(&BTreeSet::new())));
    assert_eq!(run.writes()[&at], original);
    assert!(run.judge(&[THIRD]).1);
    assert!(run.judge(&[THIRD]).1);
    assert!(!run.judge(&[THIRD]).1);
    assert_eq!(run.elements()[1].state, "accepted");
}

#[test]
fn wp523_rollback_pair_is_retried_after_the_older_group() {
    let (mut run, slots) = pairs(1, false);
    let at = fresh_site(&mut run);
    let split = blame::directives::Split {
        end: 8,
        key: KEY,
        path: MigrateRule::parse("legacy", "acme").unwrap().from,
    };
    run.p.splits.entry(at.clone()).or_default().insert(split);
    assert!(run.judge_at(&[THIRD], Some(at)).1);
    let pair = run.elements()[1].change.clone().unwrap();
    let write = run.writes()[&pair].clone();
    assert!(run.judge(&[OTHER]).1);
    assert!(!run.writes().contains_key(&pair));
    assert!(!run.p.paired.contains(&pair));
    assert_eq!(run.elements()[1].state, "unattributed");
    assert!(run.judge(&[]).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [0]);
    assert!(!run.writes().contains_key(&pair));
    assert!(run.judge(&[]).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [1]);
    assert_eq!(run.writes()[&pair], write);
    assert!(run.judge(&[OTHER]).1);
    assert_eq!(run.elements()[1].state, "refuted");
    assert_eq!(run.elements()[1].harmed, BTreeSet::from([OTHER]));
    assert!(run.writes().contains_key(&slots[0]));
    assert!(!run.writes().contains_key(&pair));
    assert!(!run.judge(&[]).1);
    assert_eq!(run.round - 1, 6);
}

fn reader_missing_pair() -> (Run, Site, Site) {
    let (mut run, _) = pairs(2, false);
    let at = fresh_site(&mut run);
    let later = spelling(&mut run, 12);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    run.p.splits.entry(at.clone()).or_default().insert(blame::directives::Split {
        end: 8,
        key: KEY,
        path: rule.from.clone(),
    });
    run.tracks.push(UnitTrack {
        observer: THIRD,
        pending_sites: None,
        main_path: b"/fresh".to_vec(),
        round0_status: Status::Ok,
        inputs: BTreeSet::from([b"/fresh".to_vec()]),
        refusal_reasons: BTreeSet::new(),
        proposed_edits_last_round: false,
        survey_indeterminate: BTreeMap::new(),
        paired_routes: 0,
        udir_witness: BTreeMap::new(),
        rounds: vec![],
    });
    assert!(run.judge_at(&[THIRD], Some(at)).1);
    let slot = run.elements()[2].change.clone().unwrap();
    (run, later, slot)
}

#[test]
fn wp523_deferred_failure_still_rejects_after_the_pair_returns() {
    let (mut run, later, slot) = reader_missing_pair();
    let original = run.writes()[&later].clone();
    assert!(run.judge(&[THIRD]).1);
    assert!(run.judge_at(&[THIRD], Some(later.clone())).1);
    assert!(run.judge_at(&[THIRD], Some(later.clone())).1);
    let (before, more) = run.judge_at(&[THIRD], Some(later.clone()));
    assert!(more);
    let row = before.isolation.unwrap();
    let [wait] = row.get("deferred_failures").unwrap().as_array().unwrap() else { panic!() };
    assert_eq!(wait.get("elements"), Some(&ids(&[2])));
    assert_eq!(wait.get("reader"), Some(&Value::Str(THIRD.to_string())));
    assert!(run.writes().contains_key(&slot));
    assert_eq!(run.writes()[&later], original);
    let (settled, more) = run.judge_at(&[THIRD], Some(later.clone()));
    assert!(!more);
    assert_eq!(run.round - 1, 6);
    assert_eq!(run.elements()[2].state, "accepted");
    assert!(settled.failures.contains_key(&later));
    assert!(run.p.trace.ledger.previous.as_ref().unwrap().rejected.contains(&THIRD));
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &run.table, rule: &rule };
    run.p.step(&settled.failures, run.round, false, &BTreeSet::new(), Some(cx));
    assert_ne!(run.writes()[&later], original);
}

#[test]
fn wp523_failure_seen_before_stripping_steps_on_the_fresh_turn() {
    let (mut run, later, slot) = reader_missing_pair();
    let original = run.writes()[&later].clone();
    let (rollback, more) = run.judge_at(&[THIRD], Some(later.clone()));
    assert!(more);
    assert_eq!(rollback.isolation.unwrap().get("stage").unwrap().as_str(), Some("steps_queued"));
    assert!(!run.writes().contains_key(&slot));
    for _ in 0..2 {
        assert!(run.judge_at(&[THIRD], Some(later.clone())).1);
        assert_eq!(run.writes()[&later], original);
    }
    let (before, more) = run.judge_at(&[THIRD], Some(later.clone()));
    assert!(more);
    assert!(before.isolation.unwrap().get("deferred_failures").is_none());
    assert_ne!(run.writes()[&later], original);
    assert!(!run.writes().contains_key(&slot));
    assert!(run.p.trace.ledger.audit.pending.is_empty());
    let (fresh, more) = run.judge(&[]);
    assert!(more);
    assert_eq!(fresh.isolation.unwrap().get("stage").unwrap().as_str(), Some("fresh_turn"));
    assert!(run.writes().contains_key(&slot));
    assert!(!run.judge(&[]).1);
    assert_eq!(run.round - 1, 7);
    assert_eq!(run.elements()[2].state, "accepted");
}

// The site, prior and written rung are present in every rebuilt map.
// Changing any one part of the step's identity invalidates its replay.
fn changed_step(change: &str) {
    let (mut run, _) = pairs(1, false);
    let (_, table, at, moving) = physical_tests::wrap_and_forwarder();
    run.table = table;
    offer(&mut run, &at, b"abc");
    let prior = run.writes()[&at].clone();
    assert!(run.judge_at(&[THIRD], Some(at.clone())).1);
    let step = run.writes()[&at].clone();
    assert_ne!(prior, step);
    assert!(run.judge(&[THIRD]).1);
    assert_eq!(run.elements()[1].kind, "spelling_step");
    assert_eq!(run.writes()[&at], prior);
    match change {
        "prior" => run.p.ladders.undo(&at),
        "rungs" => offer(&mut run, &at, b"abcd"),
        "subjects" => {
            // An existing lookup holder joins the direct subjects. The
            // union of participants used by the ledger stays identical.
            let old = transition::participants(&run.p.ladders, &run.table, &at);
            let holder = *moving.intersection(&old).next().unwrap();
            assert!(run.p.ladders.sites.get_mut(&at).unwrap().subjects.insert(holder));
            assert_eq!(transition::participants(&run.p.ladders, &run.table, &at), old);
        }
        _ => unreachable!(),
    }
    let before = run.p.ladders.sites[&at].clone();
    assert_ne!(before.chosen(), &step);
    assert!(before.rungs().iter().any(|(_, r)| *r == step));
    assert!(run.judge(&[]).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [0]);
    assert!(run.judge(&[]).1);
    let e = &run.elements()[1];
    assert_eq!(e.state, "unavailable");
    assert_eq!(e.isolation.as_ref().unwrap().state, "projection_changed");
    assert!(run.p.trace.ledger.audit.pending.is_empty());
    assert_eq!(run.p.ladders.sites[&at], before);
    assert!(!run.judge(&[]).1);
    assert_eq!(run.p.ladders.sites[&at], before);
    assert_eq!(run.elements()[0].state, "accepted");
}

#[test]
fn wp523_stripped_step_must_still_be_at_its_prior_rung() {
    changed_step("prior");
}

#[test]
fn wp523_stripped_step_rejects_a_changed_offer_list() {
    changed_step("rungs");
}

#[test]
fn wp523_stripped_step_rejects_changed_subjects_even_with_the_same_participants() {
    changed_step("subjects");
}

fn non_independent_step(case: &str) {
    let (mut run, _) = pairs(1, false);
    let at = site(b"/fresh", 5, 9);
    offer(&mut run, &at, b"abc");
    let prior = run.writes()[&at].clone();
    assert!(run.judge_at(&[THIRD], Some(at.clone())).1);
    assert_ne!(run.writes()[&at], prior);
    if case == "undone" {
        assert!(run.p.ladders.retry(&at, &prior));
    } else {
        // Feed strip the result of real geometry reduction. The earlier
        // write still occurs among the offered rungs, but cannot be
        // restored independently in either rebuilt map.
        let mut props = Proposals::default();
        let unit = case == "unit";
        let other = if unit { site(b"/fresh", 2, 3) } else { site(b"/fresh", 3, 7) };
        let mut at_offer = proposal(&at, b"abc");
        if unit {
            at_offer.rungs[0].0 = 1;
            at_offer.unit.push(other.clone());
        }
        props.add(at_offer);
        props.add(proposal(&other, b"x"));
        let rebuilt = props.reduce(|_, _| Base { rank: u32::MAX, start: false });
        assert_eq!(rebuilt.sites[&at].unit.is_some(), unit);
        assert_eq!(rebuilt.dropped.contains_key(&at), !unit);
        assert_ne!(rebuilt.sites[&at].chosen(), &prior);
        assert!(rebuilt.sites[&at].rungs().iter().any(|(_, r)| *r == prior));
        run.p.ladders.sites.extend(rebuilt.sites);
        run.p.ladders.units.extend(rebuilt.units);
        run.p.ladders.dropped.extend(rebuilt.dropped);
    }
    let fixed = run.p.ladders.sites[&at].clone();
    let (control, more) = run.judge(&[THIRD]);
    assert!(more);
    assert_eq!(control.isolation.unwrap().get("stage").unwrap().as_str(), Some("control"));
    assert_eq!(run.elements().len(), 1);
    assert_eq!(run.p.trace.ledger.audit.pending, [0]);
    assert!(!run.judge(&[THIRD]).1);
    assert_eq!(run.round - 1, 3);
    assert_eq!(run.elements()[0].state, "accepted");
    assert_eq!(run.p.ladders.sites[&at], fixed);
}

#[test]
fn wp523_strip_skips_an_already_undone_step() {
    non_independent_step("undone");
}

#[test]
fn wp523_strip_skips_a_dropped_site() {
    non_independent_step("dropped");
}

#[test]
fn wp523_strip_skips_an_atomic_member() {
    non_independent_step("unit");
}

#[test]
fn wp523_one_strip_per_rollback_even_if_the_map_steps_again() {
    let (mut run, _) = pairs(1, false);
    let at = fresh_site(&mut run);
    let later = spelling(&mut run, 12);
    let initial = run.writes()[&later].clone();
    assert!(run.judge_at(&[THIRD], Some(at)).1);
    let (rollback, more) = run.judge(&[THIRD]);
    assert!(more);
    assert_eq!(rollback.isolation.unwrap().get("stage").unwrap().as_str(), Some("steps_queued"));
    // A rebuilt map can call step while replaying its retained writes.
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &run.table, rule: &rule };
    run.p.step(
        &BTreeMap::from([(later.clone(), "binding")]),
        run.round,
        false,
        &run.live,
        Some(cx),
    );
    let next = run.writes()[&later].clone();
    assert_ne!(next, initial);
    let (control, more) = run.judge(&[THIRD]);
    assert!(more);
    assert_eq!(control.isolation.unwrap().get("stage").unwrap().as_str(), Some("control"));
    assert_eq!(run.elements().len(), 2);
    assert_eq!(run.writes()[&later], next);
    assert_eq!(run.p.trace.ledger.audit.pending, [0]);
    assert!(run.judge(&[THIRD]).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [1]);
    assert!(!run.judge(&[THIRD]).1);
    assert_eq!(run.round - 1, 5);
    assert_eq!(run.writes()[&later], next);
}

#[test]
fn wp523_stripping_a_forwarder_parks_its_trial_until_replay() {
    let (mut run, _) = pairs(1, false);
    let (plan, mut table, at, live) = physical_tests::wrap_and_forwarder();
    table.anchors.clear();
    run.p.ladders.sites.extend(plan.ladders.sites);
    run.table = table;
    run.live = live;
    assert!(run.judge_at(&[THIRD], Some(at.clone())).1);
    assert_eq!(run.elements()[1].kind, "forwarder");
    let slot = run.elements()[1].change.clone().unwrap();
    let write = run.writes()[&slot].clone();
    assert_eq!(run.p.trials.active_writes().next(), Some((&at, "forwarder")));
    assert!(run.judge(&[THIRD]).1);
    assert!(!run.writes().contains_key(&slot));
    assert!(run.p.trials.live_slots().next().is_none());
    assert!(run.p.trials.active_writes().next().is_none());
    assert!(run.judge(&[]).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [0]);
    assert!(run.p.trials.live_slots().next().is_none());
    assert!(run.judge(&[]).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [1]);
    assert_eq!(run.p.trials.active_writes().next(), Some((&at, "forwarder")));
    assert_eq!(run.writes()[&slot], write);
    assert!(!run.judge(&[]).1);
    assert_eq!(run.elements()[1].state, "accepted");
    assert_eq!(run.round - 1, 5);
}

#[test]
fn wp523_incomplete_stripped_rollback_never_discharges_a_reader() {
    let (mut run, _) = pairs(1, false);
    let at = fresh_site(&mut run);
    assert!(run.judge_at(&[THIRD], Some(at)).1);
    assert!(run.judge(&[THIRD]).1);
    let (partial, more) = run.judge_rows_missing(&[THIRD], None, &[], &[OTHER]);
    assert!(!more);
    let row = partial.isolation.unwrap();
    assert_eq!(row.get("stage").unwrap().as_str(), Some("incomplete"));
    assert_eq!(row.get("not_caused"), Some(&keys(&BTreeSet::new())));
    assert_eq!(row.get("control_round"), Some(&Value::Null));
    assert!(run.p.trace.isolation.is_none());
    assert!(run.elements().iter().all(|e| e.isolation.as_ref().unwrap().state == "incomplete"));
    assert_eq!(run.round - 1, 3);
}

fn checkpoint(run: &Run, mut blame: blame::Round) -> Value {
    let judged = run.p.trace.ledger.previous.as_ref().unwrap();
    let row =
        blame.json(run.round, &judged.overlay, &checked(run.reverse), &publication_tests::report());
    assert_eq!(row.get("uncharged_newly_rejected"), Some(&json_u64(1)));
    let isolation = row.get("isolation").unwrap();
    assert_eq!(isolation.get("stage").unwrap().as_str(), Some("control"));
    assert_eq!(isolation.get("control_round"), Some(&json_u64(run.round)));
    isolation.clone()
}

#[test]
fn wp523_plain_rollback_names_the_new_uncharged_reader() {
    for reverse in [false, true] {
        let (mut run, slots) = pairs(1, false);
        run.reverse = reverse;
        // The pair breaks THIRD but fixes OTHER. No step survives rollback.
        assert!(run.writes().contains_key(&slots[0]));
        let (bundle, more) = run.judge(&[THIRD]);
        assert!(more);
        assert_eq!(bundle.isolation.unwrap().get("stage").unwrap().as_str(), Some("unattributed"));
        assert!(!run.writes().contains_key(&slots[0]));
        let (rollback, more) = run.judge(&[OTHER]);
        assert!(more);
        assert_eq!(rollback.uncharged, BTreeSet::from([OTHER]));
        let row = checkpoint(&run, rollback);
        assert_eq!(row.get("not_caused"), Some(&keys(&BTreeSet::from([OTHER]))));
        assert!(row.get("unexplained").is_none());

        assert!(run.writes().contains_key(&slots[0]));
        assert!(run.judge(&[THIRD]).1);
        assert_eq!(run.elements()[0].state, "refuted");
        assert_eq!(run.elements()[0].harmed, BTreeSet::from([THIRD]));
        assert!(!run.writes().contains_key(&slots[0]));
        assert!(!run.judge(&[OTHER]).1);
        assert_eq!(run.round - 1, 4);
        assert_eq!(run.p.trace.ledger.previous.as_ref().unwrap().rejected, BTreeSet::from([OTHER]));
    }
}

#[test]
fn wp523_stripped_control_names_the_new_uncharged_reader() {
    for reverse in [false, true] {
        let (mut run, slots) = pairs(1, false);
        run.reverse = reverse;
        let at = fresh_site(&mut run);
        assert!(run.judge_at(&[THIRD], Some(at.clone())).1);
        let step = run.writes()[&at].clone();
        assert!(run.judge(&[THIRD]).1);
        assert_ne!(run.writes()[&at], step);
        let (stripped, more) = run.judge(&[OTHER]);
        assert!(more);
        let row = checkpoint(&run, stripped);
        assert_eq!(row.get("not_caused"), Some(&keys(&BTreeSet::from([OTHER]))));
        assert!(row.get("unexplained").is_none());
        assert!(run.writes().contains_key(&slots[0]));
        assert!(run.judge(&[THIRD, OTHER]).1);
        assert_eq!(run.elements()[0].state, "refuted");
        assert_eq!(run.elements()[0].harmed, BTreeSet::from([THIRD]));
        assert!(!run.writes().contains_key(&slots[0]));
        assert_eq!(run.writes()[&at], step);
        assert!(!run.judge(&[OTHER]).1);
        assert_eq!(run.elements()[1].state, "accepted");
        assert_eq!(run.round - 1, 5);
        assert_eq!(run.p.trace.ledger.previous.as_ref().unwrap().rejected, BTreeSet::from([OTHER]));
    }
}

#[test]
fn wp523_returning_reader_needs_the_original_rows_on_the_stripped_control() {
    for (rows, same) in [(&["original"][..], true), (&["different"][..], false)] {
        let (mut run, _) = pairs(1, false);
        let at = fresh_site(&mut run);
        assert!(run.judge_rows(&[THIRD], Some(at), &["original"]).1);
        // The retained step harms OTHER. THIRD returns only on strip.
        assert!(run.judge(&[OTHER]).1);
        let (stripped, more) = run.judge_rows(&[THIRD], None, rows);
        assert!(more);
        let row = checkpoint(&run, stripped);
        let reader = keys(&BTreeSet::from([THIRD]));
        if same {
            assert_eq!(row.get("not_caused"), Some(&reader));
            assert!(row.get("unexplained").is_none());
        } else {
            assert_eq!(row.get("not_caused"), Some(&keys(&BTreeSet::new())));
            assert_eq!(row.get("unexplained"), Some(&reader));
        }
    }
}

#[test]
fn wp523_control_report_preserves_unmatched_evidence_in_both_states() {
    let (mut run, _) = pairs(1, false);
    let at = fresh_site(&mut run);
    assert!(run.judge_rows(&[THIRD], Some(at), &["original"]).1);
    assert!(run.judge(&[OTHER]).1);
    let (blame, more) = run.judge_rows(&[THIRD], None, &["different"]);
    assert!(more);
    let mut q = run.p.trace.isolation.take().unwrap();
    assert!(q.stripped);
    let row = q.control_row(&run.p, &blame);
    assert_eq!(row.get("not_caused"), Some(&keys(&BTreeSet::new())));
    assert_eq!(row.get("unexplained"), Some(&keys(&BTreeSet::from([THIRD]))));

    // Synthetic plain input for the reporter only. In a real run THIRD
    // needs an intervening acceptance to be newly rejected again.
    q.stripped = false;
    assert_eq!(q.control_row(&run.p, &blame), row);
}
