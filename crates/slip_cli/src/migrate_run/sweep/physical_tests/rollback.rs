//! WP-471. Attribute a newly broken site only to pins introduced since
//! the image on which its last confirmation was observed.
use super::*;

#[test]
fn wp471_replayed_pin_that_breaks_the_same_confirmed_site_is_traced() {
    let mut table = repairs_at_origin();
    // No route for a forwarder at the origin. The lookup at 123 still
    // links the victim to MOVING, and the split family offers co-location.
    table.lookups.get_mut(FILE).unwrap().remove(&42);
    table.names.insert(HELD, table.names[&MOVING].clone());
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let mut p = plan(Reason::SpellRejected);
    let origin = site(FILE, 42, 43);
    let victim = site(FILE, 120, 126);
    let movers = BTreeSet::from([MOVING, OTHER]);
    let mut transition = Transition::default();

    p.last_round = 1;
    p.checked_slots.insert(victim.clone(), SiteAnswer::Confirmed);
    p.blame.push(json_obj(vec![]));
    let mut batch = Batch {
        failures: BTreeMap::from([(origin.clone(), "diagnostic")]),
        evidence_round: Some(1),
        ..Batch::default()
    };
    assert!(transition.compare(&mut p, &batch.failures, &table, true).is_none());
    let failures = BTreeMap::from([(victim.clone(), "binding")]);
    for (round, repair) in [(1, "wrap"), (2, "co_location"), (3, "hard_pin")] {
        // Each replacement starts from the same confirmed image.
        assert!(transition.apply(&mut p, &batch, round, cx, &movers));
        assert_eq!(p.trials.records.last().unwrap().get("kind").unwrap().as_str(), Some(repair));
        assert_eq!(p.pins, BTreeSet::from([MOVING]));
        assert_eq!(p.ladders.sites[&victim].number(), 1);
        p.last_round = round + 1;
        p.checked_slots.insert(origin.clone(), SiteAnswer::Confirmed);
        p.checked_slots.insert(victim.clone(), SiteAnswer::Refuted);
        p.blame.push(json_obj(vec![]));
        let replay = transition.compare(&mut p, &failures, &table, true);
        let pass = p.blame.last().unwrap();
        for field in ["sites_newly_refuted", "implicated_pins", "undone_repairs"] {
            assert_eq!(pass.get(field), Some(&json_u64(1)), "{repair}: {field}");
        }
        let broken = &pass.get("newly_refuted").unwrap().as_array().unwrap()[0];
        assert_eq!(broken.get("site"), Some(&blame::location(&victim)));
        let pin = &broken.get("pins").unwrap().as_array().unwrap()[0];
        assert_eq!(pin.get("source"), Some(&blame::location(&origin)));
        assert_eq!(pin.get("kind").unwrap().as_str(), Some(repair));
        assert_eq!(pin.get("key"), Some(&Value::Str(MOVING.to_string())));
        batch = replay.expect("rollback to the original failure");
        assert_eq!(batch.failures, BTreeMap::from([(origin.clone(), "diagnostic")]));
        assert!(p.pins.is_empty());
    }
    assert!(!transition.apply(&mut p, &batch, 4, cx, &movers));
    assert!(p.trials.exhausted.contains(&origin));
    assert!(p.pins.is_empty() && p.evidence.is_empty());
    assert_eq!(p.ladders.sites[&victim].number(), 1);

    // Only discarded images confirmed the origin. Its original failure
    // is still present when the restored image is judged unchanged.
    p.checked_slots.insert(origin, SiteAnswer::Refuted);
    p.checked_slots.insert(victim, SiteAnswer::Confirmed);
    p.blame.push(json_obj(vec![]));
    assert!(transition.compare(&mut p, &batch.failures, &table, true).is_none());
    assert_eq!(p.blame.last().unwrap().get("sites_newly_refuted"), Some(&json_u64(0)));
}

#[test]
fn wp471_diagnostic_overrules_a_confirmed_slot_in_the_baseline() {
    let mut p = plan(Reason::SpellRejected);
    let table = Physical::default();
    let mut transition = Transition::default();
    let failed = site(FILE, 10, 16);
    let clean = site(FILE, 120, 126);
    for at in [&failed, &clean] {
        p.checked_slots.insert(at.clone(), SiteAnswer::Confirmed);
    }
    let mut failures = BTreeMap::from([(failed, "diagnostic")]);
    transition.compare(&mut p, &failures, &table, true);

    failures.insert(clean.clone(), "binding");
    p.blame.push(json_obj(vec![]));
    transition.compare(&mut p, &failures, &table, true);
    let rows = p.blame[0].get("newly_refuted").unwrap().as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get("site"), Some(&blame::location(&clean)));
}

#[test]
fn wp471_preexisting_pin_is_not_implicated_by_a_batch_adding_another_key() {
    let table = Physical::default();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let mut p = plan(Reason::SpellRejected);
    let mut transition = Transition::default();
    let victim = site(FILE, 10, 16);
    p.pins.insert(MOVING);
    p.ladders.undo(&victim);
    p.checked_slots.insert(victim.clone(), SiteAnswer::Confirmed);
    // The site requests an existing pin. Only the unit adds a new one.
    let batch = Batch {
        failures: BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]),
        units: BTreeMap::from([(OTHER, "binding")]),
        ..Batch::default()
    };
    transition.compare(&mut p, &batch.failures, &table, true);
    let movers = BTreeSet::from([MOVING, OTHER]);
    assert!(transition.apply(&mut p, &batch, 1, cx, &movers));
    assert_eq!(p.pins, movers);
    p.checked_slots.insert(victim.clone(), SiteAnswer::Refuted);
    p.blame.push(json_obj(vec![]));
    let failures = BTreeMap::from([(victim, "binding")]);
    assert!(transition.compare(&mut p, &failures, &table, true).is_none());
    assert_eq!(p.blame[0].get("sites_newly_refuted"), Some(&json_u64(1)));
    assert_eq!(p.blame[0].get("implicated_pins"), Some(&json_u64(0)));
    assert_eq!(p.pins, movers);
}

#[test]
fn wp471_a_staying_declaration_cannot_take_a_wrap() {
    let table = repairs_at_origin();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let mut p = plan(Reason::SpellRejected);
    let movers = BTreeSet::from([MOVING, OTHER]);
    // The unit pin is adopted first. The opening is still live when
    // the site repair is selected in the same batch.
    let batch = Batch {
        units: BTreeMap::from([(MOVING, "binding")]),
        failures: BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]),
        ..Batch::default()
    };
    assert!(Transition::default().apply(&mut p, &batch, 1, cx, &movers));
    let repair = &p.trials.records[1];
    assert_eq!(repair.get("kind").unwrap().as_str(), Some("hard_pin"));
    assert!(!p.ladders.sites.keys().any(|s| matches!(s, Site::Insert(_))));
}

#[test]
fn wp471_a_policy_stayer_cannot_take_a_wrap_in_a_renamed_opening() {
    let table = repairs_at_origin();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let at = site(FILE, 42, 43);
    // The ordinary step filters subjects through the mover set. Give the
    // selector the full refuted site to exercise its own eligibility check.
    for moving in [false, true] {
        let mut p = plan(Reason::SpellRejected);
        let mut movers = BTreeSet::from([OTHER]);
        if moving {
            movers.insert(MOVING);
        }
        let subjects = (*p.ladders.sites[&at].subjects).clone();
        assert_eq!(subjects, BTreeSet::from([MOVING]));
        assert_eq!(p.ladders.sites[&site(FILE, 10, 16)].number(), 1);
        assert!(p.pins.is_empty());
        let choice = p.trials.choose(cx, &mut p.ladders, &at, true, subjects, &movers, &p.pins, 1);
        let [record] = p.trials.records.as_slice() else { panic!() };
        let kind = if moving { "wrap" } else { "no_subject" };
        assert_eq!(record.get("kind").unwrap().as_str(), Some(kind));
        assert_eq!(choice.trial, moving);
        assert_eq!(choice.keys.contains(&MOVING), moving);
        let cuts = p.ladders.sites.keys().filter(|s| matches!(s, Site::Insert(_))).count();
        assert_eq!(cuts, if moving { 2 } else { 0 });
    }
}

#[test]
fn wp471_no_candidate_hard_pin_count_requires_a_new_pin() {
    let table = Physical::default();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let failures = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
    for already_pinned in [false, true] {
        let mut p = plan(Reason::SpellRejected);
        if already_pinned {
            p.pins.insert(MOVING);
        }
        p.step(&failures, 1, false, &BTreeSet::from([MOVING]), Some(cx));
        let report = p.report(1, None, &p.held);
        let counts = report.get("hard_pin_no_candidate_by_class").unwrap();
        assert_eq!(counts.get("spell_rejected"), (!already_pinned).then(|| json_u64(1)).as_ref());
    }
}

#[test]
fn wp471_unit_pin_is_undone_once_for_a_found_key_or_adl_bringer() {
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let movers = BTreeSet::from([MOVING, OTHER]);
    for (found, kind, linked) in [
        (MOVING, RouteKind::OrdNs, true),
        (HELD, RouteKind::AdlNs { bringers: vec![UnitRef::Keyed(MOVING)] }, true),
        (HELD, RouteKind::OrdNs, false),
    ] {
        // Neither the written subject nor the holder names the pinned unit.
        // Its only possible link to the previously confirmed site is the route.
        let mut table = repairs_at_origin();
        let row = &mut table.lookups.get_mut(FILE).unwrap().get_mut(&123).unwrap()[0];
        row.holder = Some(UnitRef::Keyed(OTHER));
        row.routes = vec![HoldRoute { found: UnitRef::Keyed(found), kind }];
        let cx = Context { table: &table, rule: &rule };
        let mut p = plan(Reason::None);
        let mut transition = Transition::default();
        let victim = site(FILE, 120, 126);
        p.checked_slots.insert(victim.clone(), SiteAnswer::Confirmed);
        let batch = Batch {
            units: BTreeMap::from([(MOVING, "ownership_merge")]),
            evidence_round: Some(1),
            ..Batch::default()
        };
        transition.compare(&mut p, &batch.failures, &table, true);
        assert!(transition.apply(&mut p, &batch, 1, cx, &movers));
        assert_eq!(p.pins, BTreeSet::from([MOVING]));
        p.last_round = 2;
        p.checked_slots.insert(victim.clone(), SiteAnswer::Refuted);
        p.blame.push(json_obj(vec![]));
        let failures = BTreeMap::from([(victim, "binding")]);
        let replay = transition.compare(&mut p, &failures, &table, true);
        assert_eq!(p.blame[0].get("implicated_pins"), Some(&json_u64(u64::from(linked))));
        if !linked {
            assert!(replay.is_none());
            assert_eq!(p.pins, BTreeSet::from([MOVING]));
            continue;
        }
        let replay = replay.expect("restore the image before the unit pin");
        assert_eq!(replay.units, batch.units);
        assert!(replay.failures.is_empty());
        assert!(!transition.apply(&mut p, &replay, 2, cx, &movers));
        assert!(p.pins.is_empty() && p.evidence.is_empty() && p.explain.is_empty());
        assert_eq!(p.ladders.sites[&site(FILE, 10, 16)].number(), 1);
    }
}

#[test]
fn wp471_two_refused_spellings_in_one_cut_keep_one_pending_wrap() {
    let mut p = plan(Reason::SpellRejected);
    let first = site(FILE, 42, 43);
    let second = site(FILE, 45, 46);
    p.ladders.sites.insert(second.clone(), p.ladders.sites[&first].clone());
    let table = repairs_at_origin();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let failures = BTreeMap::from([(first, "diagnostic"), (second, "diagnostic")]);
    let movers = BTreeSet::from([MOVING, OTHER]);
    assert!(p.step(&failures, 1, false, &movers, Some(Context { table: &table, rule: &rule })));
    // The second spelling is already covered. A hard pin here would
    // cancel the first cut before the judge ever saw it.
    assert!(p.trials.pending.contains_key(&MOVING));
    assert!(p.evidence.is_empty());
    assert_eq!(p.ladders.sites[&site(FILE, 10, 16)].number(), 1);
}

#[test]
fn wp471_unrelated_refutation_leaves_both_wrap_halves_live() {
    let (mut p, table) = shared_opening();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let mut origin = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
    assert!(p.step(&origin, 1, false, &BTreeSet::from([MOVING, OTHER]), Some(cx)));
    // The independent refutation must be outside the trial opening.
    // The WP-466 control exercises an unrelated subject inside it at 60.
    let mut other = BTreeMap::from([(site(FILE, 120, 126), "binding")]);
    assert!(!p.trials.rejected_trials(&mut p.ladders, &mut other, &mut p.pins));
    let halves: Vec<_> = p
        .ladders
        .sites
        .iter()
        .filter_map(|(at, l)| matches!(at, Site::Insert(_)).then_some(l.number()))
        .collect();
    assert_eq!(halves, [1, 1]);
    assert_eq!(p.pins, BTreeSet::from([MOVING]));
    let insert = p.ladders.sites.keys().find(|s| matches!(s, Site::Insert(_))).unwrap();
    let failed = BTreeMap::from([(insert.clone(), "diagnostic")]);
    let rejected = p.trials.rejected_origins(&p.ladders, &failed);
    assert_eq!(rejected, BTreeSet::from([site(FILE, 42, 43)]));
    p.trace.ledger.audit.refuted_trials(rejected, &p.ladders);
    let Value::Array(rows) = p.trace.ledger.audit.json() else { panic!() };
    assert_eq!(rows[0].get("state"), Some(&Value::Str("refuted".into())));
    assert!(p.trials.rejected_trials(&mut p.ladders, &mut origin, &mut p.pins));
    assert!(p.pins.is_empty());
}

#[test]
fn wp471_unobserved_only_advances_an_independent_write_with_budget() {
    let [trial, confirmed, left, right] = [1, 3, 5, 7].map(|lo| site(FILE, lo, lo + 1));
    for (limit, next) in [(false, 2), (true, 0)] {
        let mut pass = Sweep::default();
        pass.proposals.tie([&left, &right]);
        for at in [&trial, &confirmed, &left, &right] {
            pass.proposals.add(Proposal {
                site: at.clone(),
                rungs: [b'x', b'y']
                    .into_iter()
                    .map(|b| (0, Rung::replace(vec![Piece::Literal(vec![b])])))
                    .collect(),
                subjects: vec![MOVING],
                unit: vec![],
            });
        }
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        p.blame.push(json_obj(vec![]));
        p.checked_slots.insert(confirmed.clone(), SiteAnswer::Confirmed);
        p.checked_slots.insert(left.clone(), SiteAnswer::Unobserved);
        // No independent unobserved write yet. In particular the last
        // choice must not undo both members of an atomic unit.
        assert!(!p.discard_unobserved(limit));
        p.checked_slots.insert(trial.clone(), SiteAnswer::Unobserved);
        let discarded = p.ladders.sites[&trial].chosen().clone();
        assert!(p.discard_unobserved(limit));
        // Only the final choice must retain the exact independent write
        // to suppress it if the planner returns the same proposal.
        let resets = limit.then_some((trial.clone(), discarded)).into_iter().collect();
        assert_eq!(p.trace.terminal_resets, resets);
        assert_eq!(p.steps, 1);
        assert_eq!(p.ladders.sites[&trial].number(), next);
        for at in [&confirmed, &left, &right] {
            assert_eq!(p.ladders.sites[at].number(), 1);
        }
        let expected = Value::Array(vec![blame::location(&trial)]);
        assert_eq!(p.blame[0].get("unobserved_writes"), Some(&expected));
        assert!(p.pins.is_empty() && p.history.is_empty());
    }
}
