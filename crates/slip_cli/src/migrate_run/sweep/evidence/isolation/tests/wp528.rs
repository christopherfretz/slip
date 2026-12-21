//! Compare the replayed writes independently of the schedule's trial ids.
use super::*;
use crate::migrate_run::UnitTrack;
use slip_reduce::ladder::{Piece, Proposal};

fn opening() -> (Run, Site, Site, Digest) {
    let (mut p, table, key) = physical_tests::aliases::queued_alias();
    let alias = p.trace.ledger.audit.elements[0].change.clone().unwrap();
    let at = site(b"/reader", 10, 16);
    let mut offers = Proposals::default();
    offers.add(Proposal {
        site: at.clone(),
        rungs: vec![(1, Rung::replace(vec![Piece::Literal(b"::acme".to_vec())]))],
        subjects: vec![KEY],
        unit: vec![],
    });
    p.ladders.sites.extend(offers.reduce(|_, _| Base { rank: u32::MAX, start: false }).sites);
    p.splits.insert(
        at.clone(),
        BTreeSet::from([blame::directives::Split {
            end: 17,
            key: KEY,
            path: vec![b"legacy".to_vec()],
        }]),
    );
    let mut run = Run::new(p, table);
    run.tracks.push(UnitTrack {
        observer: THIRD,
        pending_sites: None,
        main_path: b"/reader".to_vec(),
        round0_status: Status::Ok,
        inputs: BTreeSet::from([b"/reader".to_vec(), coordinates(&alias).0.to_vec()]),
        refusal_reasons: BTreeSet::new(),
        proposed_edits_last_round: false,
        survey_indeterminate: BTreeMap::new(),
        paired_routes: 0,
        udir_witness: BTreeMap::new(),
        rounds: vec![],
    });
    (run, alias, at, key)
}

#[test]
fn wp528_unavailable_alias_withdraws_its_pair_and_restores_the_earlier_rung() {
    let (mut run, alias, at, _) = opening();
    let occupied = run.p.ladders.sites[&alias].clone();
    let prior = run.p.ladders.sites[&at].chosen().clone();
    let earlier = (1, 0, "binding");
    run.p.history.insert(at.clone(), vec![earlier]);
    assert!(run.judge_at(&[THIRD], Some(at.clone())).1);
    let pair = run.elements()[1].change.clone().unwrap();
    assert_eq!(run.elements()[1].birth, BTreeSet::from([0]));
    assert_eq!(run.elements()[1].state, "parked");
    assert_eq!(run.writes().get(&at), Some(&prior));
    assert!(!run.writes().contains_key(&pair));
    // Reproduce the occupied replay slot, even though the fresh-turn
    // reservation should prevent an identical second offer in a live run.
    run.p.ladders.sites.insert(alias, occupied);
    assert!(run.judge(&[]).1);
    assert_eq!(run.elements()[0].state, "unavailable");
    assert_eq!(run.elements()[1].state, "withdrawn");
    assert_eq!(run.p.history[&at], [earlier]);
    assert_eq!(run.writes().get(&at), Some(&prior));
    assert!(!run.writes().contains_key(&pair));
    assert!(run.p.pins.is_empty());
    assert!(run.elements().iter().all(|e| !e.is_pin()));
    assert!(!run.judge(&[]).1);
}

#[test]
fn wp528_reverted_alias_does_not_leave_a_dependent_write_in_the_control() {
    let (mut run, alias, at, _) = opening();
    let prior = run.p.ladders.sites[&at].chosen().clone();
    assert!(run.judge_at(&[THIRD], Some(at.clone())).1);
    let pair = run.elements()[1].change.clone().unwrap();
    assert!(run.judge(&[]).1);
    assert!(run.writes().contains_key(&alias) && run.writes().contains_key(&pair));
    assert!(run.judge(&[THIRD]).1);
    assert_eq!(run.elements()[0].state, "refuted");
    assert_eq!(run.elements()[1].state, "withdrawn");
    assert_eq!(run.writes().get(&at), Some(&prior));
    assert!(!run.writes().contains_key(&alias) && !run.writes().contains_key(&pair));
    assert!(!run.judge(&[]).1);
}

fn pair_trial() -> (Run, Site, Site, Site) {
    let (mut run, alias, at, _) = opening();
    assert!(run.judge_at(&[THIRD], Some(at.clone())).1);
    assert!(run.judge(&[]).1);
    let pair = run.elements()[1].change.clone().unwrap();
    assert!(run.writes().contains_key(&alias) && run.writes().contains_key(&pair));
    (run, alias, at, pair)
}

#[test]
fn wp528_missing_context_casts_no_vote_and_cannot_spend_a_repair_or_pin() {
    let (mut run, alias, at, pair) = pair_trial();
    // Fault injection below the scheduler: omit a prerequisite immediately
    // before the comparison and offer both the original and inserted halves.
    run.p.ladders.undo(&alias);
    let p = &mut run.p;
    let mut blame = blame::Round::default();
    blame.binding(at.clone(), false);
    blame.binding(pair.clone(), true);
    p.capture_birth(4, &run.tracks, &run.table, &run.pins, &mut blame);
    assert!(blame.context_missing.iter().any(|v| v.get("element") == Some(&json_u64(1))
        && v.get("missing") == Some(&ids(&[0]))));
    assert!(blame.failures.is_empty());
    let before = p.trace.ledger.refuted.len();
    let report = checked(false);
    p.observe_judgment(
        1,
        &run.table,
        &[],
        &BTreeSet::new(),
        &report,
        &publication::Verdict { checked: true, verify_round: 4, ..Default::default() },
        &BTreeSet::new(),
        &mut blame,
        KEY,
    );
    assert_eq!(p.trace.ledger.refuted.len(), before);
    assert_eq!(p.trace.ledger.audit.spent(), json_u64(0));
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &run.table, rule: &rule };
    // A stale retry must be harmless even when the required element is
    // present again. The missing-context judgment never gave it a vote.
    p.trace.ledger.audit.present.insert(0);
    let count = p.trace.ledger.audit.elements.len();
    assert!(!p.step(
        &BTreeMap::from([(at, "binding")]),
        4,
        false,
        &BTreeSet::from([KEY]),
        Some(cx)
    ));
    assert_eq!(p.trace.ledger.audit.elements.len(), count);
    assert!(p.pins.is_empty());
}

#[test]
fn wp528_pair_wrong_in_its_whole_context_is_refuted_and_repair_continues() {
    let (mut run, alias, at, pair) = pair_trial();
    let mut unrelated = run.writes();
    unrelated.remove(&pair);
    let (blame, more) = run.judge_at(&[], Some(pair.clone()));
    assert!(more);
    assert!(blame.context_missing.is_empty());
    assert!(blame.failures.contains_key(&pair));
    assert_eq!(run.elements()[1].state, "reverted");
    assert_eq!(run.p.trace.ledger.audit.spent(), json_u64(1));
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    assert!(run.writes().contains_key(&alias));
    assert_eq!(run.writes(), unrelated);
    let (recheck, more) = run.judge_at(&[], Some(at.clone()));
    assert!(!more && recheck.failures.contains_key(&at));
    let cx = Context { table: &run.table, rule: &rule };
    assert!(run.p.step(
        &BTreeMap::from([(at, "directive_pair")]),
        5,
        false,
        &BTreeSet::from([KEY]),
        Some(cx)
    ));
    assert!(run.p.pins.contains(&KEY));
}

#[test]
fn wp528_cycle_is_retried_together_in_id_order_and_terminates_on_harm() {
    for harm in [false, true] {
        let (mut run, slots) = pairs(2, false);
        let audit = &mut run.p.trace.ledger.audit;
        audit.elements[0].birth.insert(1);
        audit.elements[1].birth.insert(0);
        audit.pending.reverse();
        assert!(run.judge(&[THIRD]).1);
        assert!(run.writes().is_empty());
        assert!(run.judge(&[]).1);
        assert_eq!(run.p.trace.ledger.audit.pending, [0, 1]);
        assert!(slots.iter().all(|at| run.writes().contains_key(at)));
        assert_eq!(run.judge(if harm { &[THIRD] } else { &[] }).1, harm);
        if harm {
            assert!(run.writes().is_empty());
            assert!(!run.judge(&[]).1);
        }
        let expected = if harm { "refuted" } else { "accepted" };
        assert!(run.elements().iter().all(|e| e.state == expected));
    }
}

#[test]
fn wp528_long_dependency_chain_does_not_split_or_consume_extra_trials() {
    let (mut run, _) = pairs(64, false);
    for id in 1..64 {
        run.p.trace.ledger.audit.elements[id].birth.insert(id - 1);
    }
    assert!(run.judge(&[THIRD]).1);
    assert!(run.judge(&[]).1);
    assert_eq!(run.p.trace.ledger.audit.pending, (0..64).collect::<Vec<_>>());
    assert!(!run.judge(&[]).1);
}

#[test]
fn wp528_a_second_request_cannot_recreate_a_parked_import_at_a_new_rank() {
    let (mut run, alias, _, key) = opening();
    let extra = site(b"/src/n.cpp", 44, 45);
    let original = site(b"/src/n.cpp", 42, 43);
    let prior = run.p.ladders.sites[&original].clone();
    run.p.ladders.sites.insert(extra.clone(), prior);
    run.table
        .old_names
        .get_mut(b"/src/n.cpp".as_slice())
        .unwrap()
        .insert((44, 45), BTreeSet::from([(key, key)]));
    assert!(run.judge(&[THIRD]).1);
    let mut q = run.p.trace.isolation.take().unwrap();
    let mut blame = blame::Round::default();
    blame.binding(extra.clone(), false);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &run.table, rule: &rule };
    let live = BTreeSet::from([key]);
    assert!(!q.try_fresh(&mut run.p, &mut blame, cx, &live));
    assert_eq!(run.p.trace.ledger.audit.elements.len(), 1);
    assert_eq!(run.p.ladders.sites[&alias].number(), 0);
    assert!(run.p.pins.is_empty());
    // Even without the reservation, a new rank for the same text at
    // the same anchor is another request on the existing element.
    run.p.trace.decisions.schedule.waiting.clear();
    assert!(!q.try_fresh(&mut run.p, &mut blame, cx, &live));
    let [first] = run.elements() else { panic!("expected one alias") };
    assert_eq!(first.kind, "old_spelling_alias");
    assert_eq!(first.requesters.len(), 2);
    assert_eq!(first.change.as_ref(), Some(&alias));
    assert!(run.p.trials.alias_slots().is_empty());
}

#[test]
fn wp528_failed_install_leaves_no_slot_or_guard_behind() {
    let (mut run, slots) = pairs(2, false);
    let mut source = Frame::capture(&run.p);
    source.guards.insert(slots[0].clone(), (KEY, "guard".to_string()));
    run.p.ladders.undo(&slots[0]);
    let before = run.p.ladders.clone();
    assert!(!install(&slots.into_iter().collect(), &source, &mut run.p));
    assert_eq!(run.p.ladders, before);
    assert!(run.p.guards.is_empty());
}

#[test]
fn wp528_failed_dependent_projection_restores_its_predecessor() {
    let (mut run, _, at, _) = opening();
    let prior = run.p.ladders.sites[&at].chosen().clone();
    assert!(run.judge_at(&[THIRD], Some(at.clone())).1);
    let pair = run.elements()[1].change.clone().unwrap();
    run.p.ladders.dropped.insert(pair.clone(), at.clone());
    assert!(run.judge(&[]).1);
    assert!(!run.writes().contains_key(&pair));
    assert_eq!(run.writes().get(&at), Some(&prior));
    assert!(run.p.trace.required.is_empty());
}

#[test]
fn wp528_context_is_part_of_the_vote_for_the_best_candidate() {
    let (mut run, _, at, _) = pair_trial();
    let live = BTreeSet::from([KEY]);
    let p = &mut run.p;
    p.trace.ledger.audit.present.insert(0);
    let old = p.trace.predecessors[&at][0].rung.clone();
    let plain =
        ledger::Identities::new(&p.ladders, &run.table, &live).choice(&p.ladders, &at, &old);
    let exact = ledger::Identities::new(&p.ladders, &run.table, &live)
        .with_context(&p.trace.required)
        .choice(&p.ladders, &at, &old);
    assert_ne!(plain.ctx, exact.ctx);
    assert_eq!(plain.write, exact.write);
    assert!(p.can_pin(&at, &run.table, &live));
    let vote = p.trace.ledger.refuted.remove(&exact).unwrap();
    p.trace.ledger.refuted.insert(plain, vote);
    assert!(!p.can_pin(&at, &run.table, &live));
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    p.step(
        &BTreeMap::from([(at, "binding")]),
        4,
        false,
        &live,
        Some(Context { table: &run.table, rule: &rule }),
    );
    assert!(p.pins.is_empty());
}

#[test]
fn wp528_loss_of_an_accepted_parent_restores_the_previous_choice_before_judgment() {
    let (mut run, alias, at, pair) = pair_trial();
    let original = run.p.trace.predecessors[&at][0].rung.clone();
    assert!(!run.judge(&[]).1);
    assert_eq!(run.elements()[1].state, "accepted");
    run.p.ladders.undo(&alias);
    assert!(run.p.withdraw_orphans(&run.pins));
    assert!(!run.writes().contains_key(&pair));
    assert_eq!(run.elements()[1].state, "withdrawn");
    assert_eq!(run.writes().get(&at), Some(&original));
    assert!(run.p.trace.required.is_empty());
    assert!(!run.p.withdraw_orphans(&run.pins));
}

#[test]
fn wp528_an_ordinary_rung_waits_for_its_reader_context_too() {
    let (mut run, alias, at, _) = opening();
    run.p.splits.clear();
    let prior = run.writes()[&at].clone();
    assert!(run.judge_at(&[THIRD], Some(at.clone())).1);
    assert_eq!(run.writes().get(&at), Some(&prior));
    assert!(run.p.trace.required.is_empty());
    assert!(run.judge(&[]).1);
    assert!(run.writes().contains_key(&alias));
    assert_eq!(run.p.ladders.sites[&at].number(), 0);
    assert_eq!(run.p.trace.required[&at], BTreeSet::from([0]));
    assert!(run.judge(&[THIRD]).1);
    assert_eq!(run.writes().get(&at), Some(&prior));
    assert!(run.p.trace.required.is_empty());
}

#[test]
fn wp528_sibling_reversal_does_not_replace_the_evidence_for_a_spent_request() {
    let (mut run, slots) = pairs(2, false);
    let at = site(b"/reader", 10, 11);
    let origin = Origin::of(&Source::Site(at), &run.p.ladders);
    let audit = &mut run.p.trace.ledger.audit;
    audit.elements[1].requesters.get_mut(&origin).unwrap().spent = Some(2);
    audit.contexts.insert((2, origin.clone()), BTreeSet::from([0]));
    assert_eq!(audit.request_round(&origin, 2), 1);
    assert_eq!(audit.request_round(&origin, 3), 3);
    let other = Origin::of(&Source::Site(slots[0].clone()), &run.p.ladders);
    assert_eq!(audit.request_round(&other, 2), 2);
}

#[test]
fn wp528_a_base_only_diagnosis_without_its_parent_cannot_vote_for_a_later_pin() {
    let (mut run, slots) = pairs(1, false);
    let at = site(b"/reader", 10, 11);
    let p = &mut run.p;
    let base = p.ladders.sites.get_mut(&at).unwrap();
    assert_eq!(base.rungs().len(), 1);
    assert_eq!(base.chosen(), &Rung::Base);
    base.subjects = BTreeSet::from([KEY]);
    p.trace.required.insert(at.clone(), BTreeSet::from([0]));
    let original = p.ladders.sites[&slots[0]].chosen().clone();
    let live = BTreeSet::from([KEY]);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &run.table, rule: &rule };
    let observe = |p: &mut Projection, round, missing: bool| {
        let mut blame = blame::Round::default();
        blame.binding(at.clone(), false);
        p.capture_birth(round, &[], &run.table, &run.pins, &mut blame);
        assert_eq!(blame.context_missing.len(), usize::from(missing));
        assert_eq!(blame.failures.contains_key(&at), !missing);
        p.observe_judgment(
            1,
            &run.table,
            &[],
            &live,
            &checked(false),
            &publication::Verdict { checked: true, verify_round: round, ..Default::default() },
            &BTreeSet::new(),
            &mut blame,
            KEY,
        );
    };
    p.ladders.undo(&slots[0]);
    observe(p, 2, true);
    assert!(p.trace.ledger.refuted.is_empty());
    // Put the same parent back. A stale batch still lacks a vote.
    assert!(p.ladders.retry(&slots[0], &original));
    p.trace.ledger.audit.present.insert(0);
    let vote = BTreeMap::from([(at.clone(), "binding")]);
    assert!(!p.step(&vote, 2, false, &live, Some(cx)));
    assert!(!p.can_pin(&at, &run.table, &live));
    assert!(p.pins.is_empty());
    // The very same base may be pinned on a new, complete comparison.
    observe(p, 3, false);
    assert!(p.can_pin(&at, &run.table, &live));
    assert!(p.step(&vote, 3, false, &live, Some(cx)));
    assert_eq!(p.pins, live);
    let pin = p.trace.ledger.audit.elements.last().unwrap();
    assert_eq!(pin.kind, "hard_pin");
    assert_eq!(pin.evidence_round, 3);
    assert_eq!(pin.birth, BTreeSet::from([0]));
}

#[test]
fn wp534_withdrawal_reports_lost_parent_and_reader_on_both_paths() {
    for rollback in [false, true] {
        let (mut run, alias, _, _) = pair_trial();
        if rollback {
            assert!(run.judge(&[THIRD]).1);
        } else {
            assert!(!run.judge(&[]).1);
            run.p.ladders.undo(&alias);
            assert!(run.p.withdraw_orphans(&run.pins));
        }
        assert_eq!(run.elements()[1].state, "withdrawn");
        assert!(!run.p.withdrawal.active());
        let evidence = run.p.withdrawal.json(&run.p.trace.ledger.audit.dependencies);
        let readers = keys(&BTreeSet::from([THIRD]));
        assert_eq!(evidence.get("readers"), Some(&readers));
        let [event] = evidence.get("events").unwrap().as_array().unwrap() else {
            panic!("{evidence:?}")
        };
        assert_eq!(event.get("cause").and_then(Value::as_str), Some("missing_parent"));
        assert_eq!(event.get("readers"), Some(&readers));
        assert_eq!(event.get("verify_round"), Some(&json_u64(run.round)));
        assert_eq!(event.get("parents"), Some(&ids(&[0])));
        assert_eq!(event.get("element"), Some(&json_u64(1)));
    }
}

#[test]
fn wp528_two_refutations_withdraw_only_steps_that_lost_a_parent() {
    for (isolated, together) in [(false, false), (false, true), (true, false)] {
        let (mut run, alias, route, _) = opening();
        // This third site is seen through the original reader. Its first
        // comparison reads the alias. Its second also reads the new pair.
        let at = site(b"/reader", 30, 34);
        let first = Rung::replace(vec![Piece::Literal(b"::acme::Name".to_vec())]);
        let second = Rung::replace(vec![Piece::Literal(b"acme::Name".to_vec())]);
        let mut offers = Proposals::default();
        offers.add(Proposal {
            site: at.clone(),
            rungs: vec![(1, first.clone()), (2, second.clone())],
            subjects: vec![KEY],
            unit: vec![],
        });
        run.p
            .ladders
            .sites
            .extend(offers.reduce(|_, _| Base { rank: u32::MAX, start: false }).sites);
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let live = BTreeSet::from([KEY]);
        let refute = |run: &mut Run, parents: BTreeSet<usize>| {
            let (blame, isolated) = run.judge_at(&[], Some(at.clone()));
            assert!(!isolated && blame.context_missing.is_empty());
            assert_eq!(blame.failures.get(&at), Some(&"binding"));
            let p = &mut run.p;
            assert_eq!(p.trace.context[&at], parents);
            let vote = ledger::Identities::new(&p.ladders, &run.table, &live)
                .with_context(&p.trace.context)
                .choice(&p.ladders, &at, p.ladders.sites[&at].chosen());
            assert!(p.trace.ledger.refuted.contains_key(&vote));
            let cx = Context { table: &run.table, rule: &rule };
            assert!(p.step(&blame.failures, run.round, false, &live, Some(cx)));
            assert_eq!(p.trace.required[&at], parents);
        };
        assert_eq!(run.writes()[&at], first);
        refute(&mut run, BTreeSet::from([0]));
        assert_eq!(run.writes()[&at], second);
        let earlier = (run.round, 1, "binding");
        let p = &mut run.p;
        let split = p.splits[&route].first().unwrap();
        let pair = split.try_pair(&route, &mut p.ladders, &rule).unwrap();
        p.trace.ledger.audit.nomination(
            run.round,
            &route,
            &pair,
            "directive_pair",
            &run.table,
            &p.ladders,
        );
        p.paired.insert(pair.clone());
        let later = (run.round + 1, 2, "binding");
        if isolated {
            // The failed bundle parks the second step. Its control still
            // has the first step, then the retry must carry both.
            assert!(run.judge_at(&[THIRD], Some(at.clone())).1);
            assert_eq!(run.writes()[&at], second);
            assert_eq!(run.p.trace.required[&at], BTreeSet::from([0]));
            assert!(run.judge(&[]).1);
            assert_eq!(run.p.trace.required[&at], BTreeSet::from([0, 1]));
            assert!(!run.judge(&[]).1);
        } else {
            refute(&mut run, BTreeSet::from([0, 1]));
        }
        assert_eq!(run.p.ladders.sites[&at].chosen(), &Rung::Base);
        assert_eq!(run.p.history[&at], [earlier, later]);

        run.p.ladders.undo(&pair);
        if !together {
            assert!(run.p.withdraw_orphans(&run.pins));
            assert_eq!(run.p.history[&at], [earlier]);
            assert_eq!(run.writes()[&at], second);
            assert_eq!(run.p.trace.required[&at], BTreeSet::from([0]));
            assert_eq!(run.p.trace.context[&at], BTreeSet::from([0]));
            assert!(run.p.can_pin(&at, &run.table, &live));
            assert!(!run.p.withdraw_orphans(&run.pins));
        }
        run.p.ladders.undo(&alias);
        assert!(run.p.withdraw_orphans(&run.pins));
        assert_eq!(run.writes()[&at], first);
        assert!(run.p.history[&at].is_empty());
        assert!(!run.p.trace.required.contains_key(&at));
        assert!(!run.p.trace.context.contains_key(&at));
        assert!(!run.p.trace.predecessors.contains_key(&at));
        assert!(!run.p.withdraw_orphans(&run.pins));
    }
}

fn check_schedule(faults: u64) {
    let (mut run, alias, at, _) = opening();
    let unrelated = site(b"/elsewhere", 8, 12);
    let original = run.p.ladders.sites[&at].clone();
    run.p.ladders.sites.insert(unrelated.clone(), original.clone());
    assert!(run.judge_at(&[THIRD], Some(at.clone())).1);
    assert!(run.judge(&[]).1);
    let pair = run.elements()[1].change.clone().unwrap();
    let scheduled = run.writes();
    assert!(scheduled.contains_key(&alias) && scheduled.contains_key(&pair));
    let before = run.p.trace.ledger.refuted.len();
    for attempt in 1..=faults {
        // Below the scheduler, before the driver's admission of the verdict.
        run.p.ladders.undo(&alias);
        let (blame, again) = run.judge_at(&[THIRD], Some(at.clone()));
        assert!(again && blame.failures.is_empty());
        assert_eq!(run.p.trace.ledger.previous.as_ref().unwrap().verify_round, 3);
        assert_eq!(run.p.trace.ledger.refuted.len(), before);
        assert_eq!(run.p.trace.ledger.audit.spent(), json_u64(0));
        let checkpoint = run.p.report(run.round, None);
        assert_eq!(checkpoint.get("scheduled_without_context"), Some(&json_u64(attempt)));
        let pass = checkpoint.get("blame").unwrap().as_array().unwrap().last().unwrap();
        assert_eq!(pass.get("verify_round"), Some(&json_u64(run.round)));
        assert_eq!(pass.get("scheduled_without_context"), Some(&Value::Bool(true)));
        let rows = pass.get("context_missing").unwrap().as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.get("missing") == Some(&ids(&[0]))));
        assert!(rows.iter().any(|r| r.get("site") == Some(&blame::location(&at))));
        assert!(rows.iter().any(|r| r.get("element") == Some(&json_u64(1))));
        if attempt == 1 {
            assert_eq!(run.writes(), scheduled);
        }
    }
    assert!(!run.judge(&[]).1);
    assert_eq!(run.round, 4 + faults);
    assert_eq!(run.writes().get(&unrelated), Some(original.chosen()));
    assert!(run.p.pins.is_empty());
    let summary = run.p.report(run.round, None);
    assert_eq!(summary.get("scheduled_without_context"), Some(&json_u64(faults)));
    if faults == 1 {
        assert_eq!(run.writes(), scheduled);
        assert!(run.elements().iter().all(|e| e.state == "accepted"));
    } else {
        assert_eq!(run.elements()[0].state, "unavailable");
        assert_eq!(run.elements()[1].state, "withdrawn");
        assert_eq!(run.writes().get(&at), Some(original.chosen()));
        assert!(!run.writes().contains_key(&pair));
        assert!(!run.writes().contains_key(&alias));
    }
}

#[test]
fn wp534_a_rejected_reader_of_a_directive_is_not_a_vote_on_that_directive() {
    let (run, _, _, slot) = pair_trial();
    let mut verdict = publication::Verdict::default();
    verdict.rejected.entry(THIRD).or_default();
    for already_rejected in [true, false] {
        let mut blame = blame::Round::default();
        let previous = if already_rejected { BTreeSet::from([THIRD]) } else { BTreeSet::new() };
        let undo = blame.rejected_pairs(
            BTreeSet::from([slot.clone()]),
            &run.tracks,
            &verdict,
            &run.p.ladders,
            Some(&previous),
        );
        assert_eq!(undo.contains(&slot), !already_rejected);
        assert_eq!(blame.failures.contains_key(&slot), !already_rejected);
    }
}

#[test]
fn wp528_driver_rechecks_the_exact_scheduled_pair_after_a_missing_opening() {
    check_schedule(1);
}

#[test]
fn wp528_driver_retires_a_permanently_missing_opening_after_one_recheck() {
    check_schedule(2);
}

// Withdrawal can remove a dependency outside the orphan's own file.
// The terminal comparison may have already reset the orphan to base.
fn orphan_after_reset(reset: bool) {
    let (mut run, alias, _, key) = opening();
    let at = site(b"/reader", 30, 34);
    let prior = Rung::replace(vec![Piece::Literal(b"::acme::h".to_vec())]);
    let next = Rung::replace(vec![Piece::Literal(b"acme::h".to_vec())]);
    let mut offers = Proposals::default();
    offers.add(Proposal {
        site: at.clone(),
        rungs: vec![(1, prior.clone()), (2, next.clone())],
        subjects: vec![KEY],
        unit: vec![],
    });
    run.p.ladders.sites.extend(offers.reduce(|_, _| Base { rank: u32::MAX, start: false }).sites);
    // Both readers read the source file. Only THIRD reads the import.
    let mut other = run.tracks[0].clone();
    other.observer = OTHER;
    other.inputs.remove(coordinates(&alias).0);
    run.tracks.push(other);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let live = BTreeSet::from([KEY, key]);
    let (blame, isolated) = run.judge_at(&[], Some(at.clone()));
    let cx = Context { table: &run.table, rule: &rule };
    assert!(!isolated);
    assert!(run.p.step(&blame.failures, run.round, false, &live, Some(cx)));
    assert_eq!(run.p.trace.required[&at], BTreeSet::from([0]));
    assert_eq!(run.writes()[&at], next);
    let (control, isolated) = run.judge_at(&[], reset.then(|| at.clone()));
    assert!(!isolated);
    let p = &mut run.p;
    p.save_best(&run.pins, &control, &run.table, &live);
    assert!(p.select_best(&run.pins));
    p.trace.end.checks = Some(1);
    let expected = if reset { &Rung::Base } else { &next };
    assert_eq!(p.ladders.sites[&at].chosen(), expected);
    let terminal = publication::Verdict {
        checked: true,
        verify_round: run.round + 1,
        rejected: BTreeMap::from([(THIRD, publication::Rejection::default())]),
        ..Default::default()
    };
    assert!(p.propose_withdrawal(
        &run.tracks,
        &terminal,
        &run.table,
        &live,
        1,
        withdraw::Refuted::default(),
    ));
    assert_eq!(p.ladders.sites[&alias].chosen(), &Rung::Base);
    assert_eq!(p.ladders.sites[&at].chosen(), expected);
    assert!(p.withdraw_orphans(&run.pins));
    assert!(!p.trace.required.contains_key(&at));
    assert!(!p.trace.predecessors.contains_key(&at));
    assert!(p.history[&at].is_empty());
    assert_eq!(p.ladders.sites[&at].chosen(), if reset { &Rung::Base } else { &prior });
}

#[test]
fn wp543_withdrawal_does_not_revive_a_terminal_reset() {
    orphan_after_reset(true);
}

#[test]
fn wp543_withdrawal_can_still_restore_a_live_orphan() {
    orphan_after_reset(false);
}
