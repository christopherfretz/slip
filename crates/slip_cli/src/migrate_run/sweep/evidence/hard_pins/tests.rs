//! Exercise the real repair order, including the ledger comparison
//! between a successful import and the residual pin requests.
use super::*;
use slip_model::migrate::MigrateRule;

const SITE_KEY: Digest = Digest([21; 32]);
const UNIT_KEY: Digest = Digest([22; 32]);

fn judge(p: &mut Projection, cx: Context<'_>, live: &BTreeSet<Digest>, round: u64, batch: &Batch) {
    let mut blame = blame::Round::default();
    for site in batch.failures.keys() {
        blame.binding(site.clone(), false);
    }
    blame.units.clone_from(&batch.units);
    p.observe_judgment(
        1,
        cx.table,
        &[],
        live,
        &publication_tests::checked(),
        &publication::Verdict { verify_round: round, checked: true, ..Default::default() },
        &BTreeSet::new(),
        &mut blame,
        Digest([round as u8; 32]),
    );
}

fn add_pin(p: &mut Projection, path: &[u8]) -> Batch {
    let at = site(path, 2, 3);
    let mut claims = Proposals::default();
    claims.observe(at.clone(), &[SITE_KEY], Reason::None);
    p.ladders.sites.extend(claims.reduce(|_, _| Base { rank: u32::MAX, start: false }).sites);
    Batch { failures: BTreeMap::from([(at, "binding")]), ..Batch::default() }
}

#[test]
fn wp542_import_is_judged_before_site_and_unit_pins_in_either_order() {
    for path in [b"/a", b"/z"] {
        let (mut p, mut table, at, mut live) = physical_tests::wrap_and_forwarder();
        table.anchors.clear();
        live.extend([SITE_KEY, UNIT_KEY]);
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let cx = Context { table: &table, rule: &rule };
        let mut pins = add_pin(&mut p, path);
        pins.units.insert(UNIT_KEY, "diagnostic");
        let mut mixed = pins.clone();
        mixed.failures.insert(at.clone(), "diagnostic");
        let mut transition = Transition::default();
        judge(&mut p, cx, &live, 1, &mixed);
        assert!(transition.apply(&mut p, &mixed, 1, cx, &live));
        let audit = &p.trace.ledger.audit;
        assert_eq!(audit.pending, [0]);
        assert_eq!(audit.elements[0].kind, "forwarder");
        assert!(p.pins.is_empty() && p.trials.hard.is_empty() && p.evidence.is_empty());
        assert_eq!(p.trials.records.len(), 1);
        assert!(p.waiting_for_pins);
        judge(&mut p, cx, &live, 2, &pins);
        assert!(transition.apply(&mut p, &pins, 2, cx, &live));
        let audit = &p.trace.ledger.audit;
        assert_eq!(audit.elements[0].state, "accepted");
        assert_eq!(audit.pending, [1, 2]);
        assert!(
            audit
                .pending
                .iter()
                .all(|&id| audit.elements[id].is_pin() && audit.elements[id].evidence_round == 2)
        );
        assert_eq!(p.pins, BTreeSet::from([SITE_KEY, UNIT_KEY]));
        assert_eq!(p.trials.active_writes().next(), Some((&at, "forwarder")));
    }
}

#[test]
fn wp542_only_repair_needs_a_judged_failure_of_the_old_spelling() {
    let (mut p, mut table, _, live) = physical_tests::wrap_and_forwarder();
    table.lookups.clear();
    let at = site(b"/src/n.cpp", 120, 126);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let batch = Batch { failures: BTreeMap::from([(at.clone(), "binding")]), ..Batch::default() };
    let mut transition = Transition::default();
    assert_ne!(p.ladders.sites[&at].number(), 0);
    judge(&mut p, cx, &live, 1, &batch);
    // The cursor was restored after the vote on the edited spelling.
    p.ladders.undo(&at);
    assert!(!transition.apply(&mut p, &batch, 1, cx, &live));
    assert!(p.pins.is_empty() && p.trace.ledger.audit.pending.is_empty());
    judge(&mut p, cx, &live, 2, &batch);
    assert!(transition.apply(&mut p, &batch, 2, cx, &live));
    assert_eq!(p.pins, BTreeSet::from([Digest([2; 32])]));
    let audit = &p.trace.ledger.audit;
    assert_eq!(audit.pending, [0]);
    assert_eq!(audit.elements[0].kind, "hard_pin");
    assert_eq!(audit.elements[0].evidence_round, 2);
}

#[test]
fn wp542_queued_import_blocks_a_fresh_pin_until_it_settles() {
    let (mut p, mut table, at, mut live) = physical_tests::wrap_and_forwarder();
    table.anchors.clear();
    live.insert(SITE_KEY);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let pins = add_pin(&mut p, b"/pin");
    let import = Batch { failures: BTreeMap::from([(at, "diagnostic")]), ..Batch::default() };
    let mut transition = Transition::default();
    judge(&mut p, cx, &live, 1, &import);
    assert!(transition.apply(&mut p, &import, 1, cx, &live));
    let pending = std::mem::take(&mut p.trace.ledger.audit.pending);
    p.trace.decisions.schedule.enqueue(2, &pending);
    judge(&mut p, cx, &live, 3, &pins);
    assert!(!transition.apply(&mut p, &pins, 3, cx, &live));
    assert!(p.pins.is_empty() && p.trace.ledger.audit.pending.is_empty());
    let report = p.report(1, None);
    assert_eq!(report.get("unserved_site_count").and_then(Value::as_u64), Some(1));
    let [row] = report.get("unserved_sites").unwrap().as_array().unwrap() else {
        panic!("{report:?}")
    };
    assert_eq!(row.get("site"), Some(&blame::location(&site(b"/pin", 2, 3))));
    assert_eq!(row.get("verify_round").and_then(Value::as_u64), Some(3));
    assert_eq!(row.get("reason").and_then(Value::as_str), Some("soft_repairs_pending"));
    assert!(
        row.get("skipped")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .any(|slot| slot.get("kind").and_then(Value::as_str) == Some("old_spelling_alias"))
    );
    let group = p.trace.decisions.schedule.pop().unwrap();
    p.trace.ledger.audit.pending = group.ids;
    judge(&mut p, cx, &live, 4, &pins);
    assert!(transition.apply(&mut p, &pins, 4, cx, &live));
    assert!(p.trace.unserved.is_empty());
    assert_eq!(p.pins, BTreeSet::from([SITE_KEY]));
    assert_eq!(p.trace.ledger.audit.elements[0].state, "accepted");
}

#[test]
fn wp542_ordinary_spelling_step_does_not_delay_co_location() {
    let (mut p, mut table, at, live) = physical_tests::wrap_and_forwarder();
    table.anchors.clear();
    table.lookups.clear();
    table.names.insert(Digest([3; 32]), table.names[&Digest([1; 32])].clone());
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let mut batch = Batch { failures: BTreeMap::from([(at, "diagnostic")]), ..Batch::default() };
    let other = site(b"/src/n.cpp", 120, 126);
    batch.failures.insert(other.clone(), "binding");
    judge(&mut p, cx, &live, 1, &batch);
    let mut transition = Transition::default();
    assert!(transition.apply(&mut p, &batch, 1, cx, &live));
    assert_eq!(p.ladders.sites[&other].number(), 0);
    let audit = &p.trace.ledger.audit;
    assert_eq!(audit.pending, [0]);
    assert_eq!(audit.elements[0].kind, "co_location");
    assert_eq!(p.pins, BTreeSet::from([Digest([1; 32])]));
}

#[test]
fn wp542_definition_recheck_cannot_replan_over_a_wrap_trial() {
    let (mut p, table, at, mut live) = physical_tests::wrap_and_forwarder();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    live.insert(UNIT_KEY);
    let batch = Batch { failures: BTreeMap::from([(at, "diagnostic")]), ..Batch::default() };
    judge(&mut p, cx, &live, 1, &batch);
    assert!(Transition::default().apply(&mut p, &batch, 1, cx, &live));
    assert!(!p.repair_recheck(RecheckFailure::Unit(UNIT_KEY), &table, &live, Some(1)));
    assert!(!p.pins.contains(&UNIT_KEY));
    assert_eq!(p.trace.ledger.audit.pending, [0]);
    assert_eq!(p.trace.ledger.audit.elements[0].kind, "wrap");
}

#[test]
fn wp542_fresh_pin_replan_cannot_introduce_a_new_import() {
    fresh_pin_replan(false);
}

#[test]
fn wp542_pin_replay_defers_a_routed_pair_to_a_fresh_turn() {
    fresh_pin_replan(true);
}

fn fresh_pin_replan(route: bool) {
    let (mut previous, mut table, at, mut live) = physical_tests::wrap_and_forwarder();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    live.insert(SITE_KEY);
    let pins = add_pin(&mut previous, b"/pin");
    let mut blame = blame::Round::default();
    blame.binding(at.clone(), false);
    previous.observe_judgment(
        1,
        &table,
        &[],
        &live,
        &publication_tests::checked(),
        &publication::Verdict { verify_round: 1, checked: true, ..Default::default() },
        &BTreeSet::new(),
        &mut blame,
        Digest([1; 32]),
    );
    previous.step_before_replan(&mut blame, 1, cx, &live);
    assert_eq!(previous.trials.active_writes().next(), Some((&at, "wrap")));
    previous.trace.cursor.spend(&at, "wrap");
    judge(&mut previous, cx, &live, 2, &pins);
    assert!(Transition::default().apply(&mut previous, &pins, 2, cx, &live));
    assert_eq!(previous.pins, BTreeSet::from([SITE_KEY, Digest([1; 32])]));
    previous.remember_writes();
    let (mut retry, _, _, _) = physical_tests::wrap_and_forwarder();
    retry.resume(previous.trace);
    if route {
        // The new map has a usable directive for this reader. The
        // request on the carried base must not turn it into a joint trial.
        let Site::Range(r) = &at else { unreachable!() };
        let path = b"/source".to_vec();
        let reader = Digest([9; 32]);
        table
            .directive_routes
            .entry(r.clone())
            .or_default()
            .entry(reader)
            .or_default()
            .insert((path.clone(), 0));
        table
            .directives
            .entry(path.clone())
            .or_default()
            .entry((0, 4))
            .or_default()
            .insert((1, 2, SITE_KEY, false));
        retry.survey.directives.entry((path, 0)).or_default().insert(rule.from.clone());
        let origin = Origin::of(&Source::Site(at.clone()), &retry.ladders);
        retry.trace.ledger.audit.signals.entry((2, origin)).or_default().readers.insert(reader);
    }
    let cx = Context { table: &table, rule: &rule };
    retry.read_ledger(&table, &live, None, None, 3).unwrap();
    retry.replay_writes(cx, &live);
    assert_eq!(retry.trials.active_writes().collect::<Vec<_>>(), [(&at, "wrap"); 2]);
    assert_eq!(retry.trace.ledger.audit.pending, [1]);
    assert!(retry.paired.is_empty());
    if route {
        judge(&mut retry, cx, &live, 3, &Batch::default());
        let mut requests = BTreeSet::from([at]);
        assert!(retry.routed_pairs(&mut requests, 2, cx, &live));
        assert!(requests.is_empty());
        assert_eq!(retry.paired.len(), 1);
    }
}

#[test]
fn wp542_spelling_retry_does_not_delay_a_declaration_pin() {
    let (mut p, table, _, mut live) = physical_tests::wrap_and_forwarder();
    let at = site(b"/src/n.cpp", 120, 126);
    p.ladders.undo(&at);
    live.insert(UNIT_KEY);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let mut batch = Batch {
        failures: BTreeMap::from([(at.clone(), "binding")]),
        units: BTreeMap::from([(UNIT_KEY, "diagnostic")]),
        ..Batch::default()
    };
    judge(&mut p, cx, &live, 1, &batch);
    let mut blame = blame::Round::default();
    blame.binding(at.clone(), false);
    assert!(p.prepare_retries(&mut blame, &table, &live));
    assert_eq!(p.ladders.sites[&at].number(), 1);
    batch.failures = blame.failures;
    assert!(batch.failures.is_empty());
    let mut transition = Transition::default();
    assert!(transition.apply(&mut p, &batch, 1, cx, &live));
    assert_eq!(p.pins, BTreeSet::from([UNIT_KEY]));
}

#[test]
fn wp542_pin_replay_requires_the_accepted_import_and_its_requester() {
    use slip_model::edits::Side;
    let (mut p, table, key) = physical_tests::aliases::queued_alias();
    let audit = &p.trace.ledger.audit;
    let alias = &audit.elements[0];
    let Origin::Site(SiteId::Range(mut at)) = alias.origin.clone() else { unreachable!() };
    let Some(Site::Insert(mut slot)) = alias.change.clone() else { unreachable!() };
    let text = alias.text.as_str().unwrap().as_bytes().to_vec();
    assert!(!audit.accepted_alias(&at, &slot, &text));
    p.judge_failures(&BTreeMap::new(), 2, &BTreeSet::from([key]), &table);
    let audit = &p.trace.ledger.audit;
    assert!(audit.accepted_alias(&at, &slot, &text));
    slot.rank += 1;
    assert!(audit.accepted_alias(&at, &slot, &text));
    assert!(!audit.accepted_alias(&at, &slot, b"different text"));
    at.lo += 1;
    at.hi += 1;
    assert!(!audit.accepted_alias(&at, &slot, &text));
    at.lo -= 1;
    at.hi -= 1;
    slot.at += 1;
    assert!(!audit.accepted_alias(&at, &slot, &text));
    slot.at -= 1;
    slot.side = match slot.side {
        Side::Before => Side::After,
        Side::After => Side::Before,
    };
    assert!(!audit.accepted_alias(&at, &slot, &text));
}

#[test]
fn wp542_deferred_site_and_unit_survive_an_unrelated_accepted_write() {
    let (mut p, mut table, at, mut live) = physical_tests::wrap_and_forwarder();
    table.anchors.clear();
    live.extend([SITE_KEY, UNIT_KEY]);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let mut mixed = add_pin(&mut p, b"/pin");
    mixed.units.insert(UNIT_KEY, "diagnostic");
    mixed.failures.insert(at, "diagnostic");
    let mut transition = Transition::default();
    judge(&mut p, cx, &live, 1, &mixed);
    assert!(transition.apply(&mut p, &mixed, 1, cx, &live));
    assert!(p.pins.is_empty());
    // This fresh turn is still needed for another reader, even though
    // the two first-reader diagnostics are no longer emitted.
    let empty = Batch::default();
    judge(&mut p, cx, &live, 2, &empty);
    assert!(transition.apply(&mut p, &empty, 2, cx, &live));
    let audit = &p.trace.ledger.audit;
    assert_eq!(audit.elements[0].state, "accepted");
    assert_eq!(p.pins, BTreeSet::from([SITE_KEY, UNIT_KEY]));
    assert_eq!(audit.pending.len(), 2);
    for &id in &audit.pending {
        let e = &audit.elements[id];
        assert_eq!((e.kind, e.round, e.evidence_round), ("hard_pin", 2, 1));
    }
}

#[test]
fn wp542_confirmed_site_withdraws_only_its_own_deferred_vote() {
    let (mut p, mut table, at, mut live) = physical_tests::wrap_and_forwarder();
    table.anchors.clear();
    live.extend([SITE_KEY, UNIT_KEY]);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let mut mixed = add_pin(&mut p, b"/pin");
    let origin = mixed.failures.keys().next().unwrap().clone();
    mixed.units.insert(UNIT_KEY, "diagnostic");
    mixed.failures.insert(at, "diagnostic");
    let mut transition = Transition::default();
    judge(&mut p, cx, &live, 1, &mixed);
    assert!(transition.apply(&mut p, &mixed, 1, cx, &live));
    p.checked_slots.insert(origin, SiteAnswer::Confirmed);
    let empty = Batch::default();
    judge(&mut p, cx, &live, 2, &empty);
    assert!(transition.apply(&mut p, &empty, 2, cx, &live));
    assert_eq!(p.pins, BTreeSet::from([UNIT_KEY]));
    assert_eq!(p.trace.ledger.audit.pending.len(), 1);
}

#[test]
fn wp542_two_reader_votes_at_one_deferred_site_retain_their_evidence() {
    let (mut p, mut table, at, mut live) = physical_tests::wrap_and_forwarder();
    table.anchors.clear();
    live.insert(SITE_KEY);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let mut mixed = add_pin(&mut p, b"/pin");
    let origin =
        Origin::of(&Source::Site(mixed.failures.keys().next().unwrap().clone()), &p.ladders);
    mixed.failures.insert(at, "diagnostic");
    let mut transition = Transition::default();
    judge(&mut p, cx, &live, 1, &mixed);
    // Supply the two observers of the same binding at the audit boundary.
    let readers = BTreeSet::from([Digest([31; 32]), Digest([32; 32])]);
    let signals = p.trace.ledger.audit.signals.get_mut(&(1, origin.clone())).unwrap();
    signals.readers.clone_from(&readers);
    for &reader in &readers {
        signals.counts.insert((reader, blame::Vote::Binding), 1);
    }
    assert!(transition.apply(&mut p, &mixed, 1, cx, &live));
    assert!(p.pins.is_empty());
    let next = Batch::default();
    judge(&mut p, cx, &live, 2, &next);
    assert!(transition.apply(&mut p, &next, 2, cx, &live));
    let audit = &p.trace.ledger.audit;
    let [id] = audit.pending.as_slice() else { panic!() };
    let pin = &audit.elements[*id];
    assert_eq!(pin.keys, BTreeSet::from([SITE_KEY]));
    let request = &pin.requesters[&origin];
    assert_eq!(request.round, 1);
    assert_eq!(request.signals.readers, readers);
    assert_eq!(request.signals.counts.len(), 2);
}

#[test]
fn wp549_multiple_targets_survives_a_deferred_pin_without_spending_the_request() {
    let (mut p, mut table, _, _) = physical_tests::wrap_and_forwarder();
    let at = site(b"/src/n.cpp", 120, 126);
    let first = Digest([1; 32]);
    let second = Digest([3; 32]);
    let live = BTreeSet::from([first, second]);
    p.ladders.sites.get_mut(&at).unwrap().subjects.clone_from(&live);
    table.anchors.clear();
    table.lookups.clear();
    table
        .old_names
        .entry(b"/src/n.cpp".to_vec())
        .or_default()
        .insert((120, 126), BTreeSet::from([(first, first), (second, second)]));
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let failures = BTreeMap::from([(at.clone(), "binding")]);
    // A cursor reset after the judgment of a write is not a judgment of base.
    p.judge_failures(&failures, 1, &table, &live);
    p.ladders.undo(&at);
    assert!(!p.step(&failures, 1, false, &live, Some(cx)));
    assert_eq!(p.ladders.sites[&at].number(), 0);
    assert!(p.pins.is_empty() && p.trials.records.is_empty());
    let report = p.report(1, None);
    assert_eq!(report.get("unserved_site_count").and_then(Value::as_u64), Some(1));
    let [row] = report.get("unserved_sites").unwrap().as_array().unwrap() else {
        panic!("expected one exhausted site")
    };
    assert_eq!(row.get("site"), Some(&blame::location(&at)));
    assert_eq!(row.get("verify_round").and_then(Value::as_u64), Some(1));
    assert_eq!(row.get("reason").and_then(Value::as_str), Some("pin_not_eligible"));
    let alias = &row.get("skipped").unwrap().as_array().unwrap()[2];
    assert_eq!(alias.get("kind").and_then(Value::as_str), Some("old_spelling_alias"));
    assert_eq!(alias.get("reason").and_then(Value::as_str), Some("multiple_targets"));
    // A new judgment may repair the same site. Reporting did not spend it.
    assert!(p.judged_step(&failures, 2, false, &live, Some(cx)));
    assert_eq!(p.pins, live);
    assert!(p.trace.unserved.is_empty());
}
