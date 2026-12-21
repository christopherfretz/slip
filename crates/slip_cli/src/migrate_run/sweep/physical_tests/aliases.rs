use super::*;
use slip_model::designator::{DesignatorHow, ScopeSeg};
use slip_reduce::fold::DeclarationRoot;

const HEADER: &[u8] = b"/src/decl.h";

// A prior declaration in a header supplies a free anchor. The diagnostic
// is in the definition in FILE, where a wrap can also be offered.
fn fixture() -> (Projection, Physical) {
    let mut p = plan(Reason::None);
    let opening = p.ladders.sites[&site(FILE, 10, 16)].clone();
    p.ladders.sites.insert(site(HEADER, 10, 16), opening);
    let mut table = repairs_at_origin();
    table.lookups.clear();
    table.roots.insert(
        HEADER.to_vec(),
        vec![DeclarationRoot {
            open: 0,
            end: 34,
            sites: BTreeSet::from([(10, 16)]),
            units: BTreeSet::from([MOVING]),
        }],
    );
    table.root_closes.insert(HEADER.to_vec(), BTreeMap::from([(0, (33, 34))]));
    table
        .old_names
        .entry(FILE.to_vec())
        .or_default()
        .insert((42, 43), BTreeSet::from([(MOVING, MOVING)]));
    (p, table)
}

fn trial(p: &mut Projection, table: &Physical, reason: &'static str) -> String {
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let failures = BTreeMap::from([(site(FILE, 42, 43), reason)]);
    p.step(&failures, 1, false, &BTreeSet::from([MOVING]), Some(Context { table, rule: &rule }));
    p.trials.records[0].get("kind").unwrap().as_str().unwrap().to_owned()
}

#[test]
fn wp511_alias_follows_wrap_and_precedes_co_location_and_pin() {
    let (mut p, table) = fixture();
    assert_eq!(trial(&mut p, &table, "diagnostic"), "wrap");
    let (mut p, mut table) = fixture();
    table.anchors.clear();
    assert_eq!(trial(&mut p, &table, "diagnostic"), "old_spelling_alias");
    assert!(p.pins.is_empty());
    assert_eq!(p.trials.alias_slots().len(), 1);
    let (mut p, _) = fixture();
    // A same-name stayer now precludes the alias and supplies a co-location option.
    table.names.insert(HELD, table.names[&MOVING].clone());
    assert_eq!(trial(&mut p, &table, "diagnostic"), "co_location");
    let (mut p, _) = fixture();
    table.old_names.clear();
    table.names.remove(&HELD);
    assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin");
}

#[test]
fn wp511_alias_excludes_anonymous_unnamed_and_non_declared_designators() {
    for how in [
        DesignatorHow::BlockFirst,
        DesignatorHow::FriendFirst,
        DesignatorHow::UsingDecl,
        DesignatorHow::Declared,
    ] {
        let (mut p, mut table) = fixture();
        table.anchors.clear();
        let name = &mut table.names.get_mut(&MOVING).unwrap().1;
        name.how = how;
        if how == DesignatorHow::Declared {
            name.scope.push(ScopeSeg::unnamed(false));
        }
        assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin", "{how:?}");
    }
    let (mut p, mut table) = fixture();
    table.anchors.clear();
    table.names.get_mut(&MOVING).unwrap().1.spelling.clear();
    assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin");
}

#[test]
fn wp511_alias_requires_a_direct_landing_and_a_live_moving_subject() {
    for case in ["undone", "pinned", "other_subject", "indirect"] {
        let (mut p, mut table) = fixture();
        table.anchors.clear();
        match case {
            "undone" => {
                p.ladders.undo(&site(HEADER, 10, 16));
            }
            "pinned" => {
                p.pins.insert(MOVING);
            }
            "other_subject" => {
                table
                    .old_names
                    .get_mut(FILE)
                    .unwrap()
                    .insert((42, 43), BTreeSet::from([(HELD, HELD)]));
            }
            _ => {}
        }
        let reason = if case == "indirect" { "repair" } else { "diagnostic" };
        assert_ne!(trial(&mut p, &table, reason), "old_spelling_alias", "{case}");
        assert!(p.trials.alias_slots().is_empty());
    }
}

#[test]
fn wp514_unit_without_a_site_accounts_for_all_skipped_repairs() {
    let (mut p, table) = fixture();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    assert!(p.repair_units(
        &BTreeMap::from([(MOVING, "finding")]),
        1,
        cx,
        &BTreeSet::from([MOVING])
    ));
    let skipped = p.trials.records[0].get("skipped").unwrap().as_array().unwrap();
    assert_eq!(skipped.len(), 4);
    assert_eq!(skipped[2].get("kind").unwrap().as_str(), Some("old_spelling_alias"));
    assert_eq!(skipped[2].get("reason").unwrap().as_str(), Some("unit_without_site"));
}

#[test]
fn wp517_split_regenerates_writes_but_needs_fresh_evidence_to_pin() {
    let at = site(FILE, 42, 43);
    let live = BTreeSet::from([MOVING, OTHER]);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    for kind in ["wrap", "forwarder", "old_spelling_alias", "co_location"] {
        let (mut old, mut table) = fixture();
        if kind != "wrap" {
            table.anchors.clear();
        }
        match kind {
            "forwarder" => table.lookups = repairs_at_origin().lookups,
            "co_location" => {
                table.names.insert(HELD, table.names[&MOVING].clone());
            }
            _ => {}
        }
        let cx = Context { table: &table, rule: &rule };
        let mut blame = blame::Round::default();
        blame.binding(at.clone(), true);
        old.observe_judgment(
            1,
            &table,
            &[],
            &live,
            &publication_tests::checked(),
            &publication::Verdict { verify_round: 1, checked: true, ..Default::default() },
            &BTreeSet::new(),
            &mut blame,
            Digest([7; 32]),
        );
        old.step_before_replan(&mut blame, 1, cx, &live);
        if kind == "co_location" {
            assert!(old.pins.is_empty() && old.trials.records.is_empty());
        }
        old.remember_writes();
        old.trace.ledger.audit.remove_unjudged();
        let (mut next, _) = fixture();
        next.resume(old.trace);
        next.read_ledger(&table, &live, None, None, 2).unwrap();
        next.replay_writes(cx, &live);
        if kind == "co_location" {
            assert!(next.pins.is_empty() && next.trials.records.is_empty());
            assert_eq!(trial(&mut next, &table, "diagnostic"), kind);
            assert!(next.pins.contains(&MOVING));
        } else {
            assert_eq!(next.trials.active_writes().next(), Some((&at, kind)));
        }
    }
}

// The hidden claim has its own namespace route and mover. Only that
// mover lacks a guarded close. Borrowing the first name's anchor would
// produce a second import and turn a prediction into a false proof.
#[test]
fn wp521_missing_anchor_is_counted_without_spending_the_hidden_site() {
    let (mut p, mut table) = fixture();
    table.anchors.clear();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let live = BTreeSet::from([MOVING, OTHER]);
    let reader = Digest([7; 32]);
    let seed = site(FILE, 42, 43);
    let hidden = site(FILE, 52, 53);
    let mut names = Proposals::default();
    names.observe(hidden.clone(), &[OTHER], Reason::None);
    p.ladders.sites.extend(names.reduce(|_, _| Base { rank: u32::MAX, start: true }).sites);
    let name = table.names.remove(&HELD).unwrap();
    table.names.insert(OTHER, name);
    table.old_names.get_mut(FILE).unwrap().insert((52, 53), BTreeSet::from([(OTHER, OTHER)]));
    table.old_readers.insert(
        FILE.to_vec(),
        BTreeMap::from([
            ((42, 43), BTreeSet::from([reader])),
            ((52, 53), BTreeSet::from([reader])),
        ]),
    );
    let mut blame = blame::Round::default();
    blame.binding(seed.clone(), false);
    blame.sites.get_mut(&seed).unwrap().readers.insert(reader);
    p.observe_judgment(
        1,
        &table,
        &[],
        &live,
        &publication_tests::checked(),
        &publication::Verdict { verify_round: 1, checked: true, ..Default::default() },
        &BTreeSet::new(),
        &mut blame,
        Digest([8; 32]),
    );
    p.blame.push(json_obj(vec![("verify_round", json_u64(1))]));
    assert!(p.step(&blame.failures, 1, false, &live, Some(Context { table: &table, rule: &rule })));
    let report = p.report(1, None);
    let pass = &report.get("blame").unwrap().as_array().unwrap()[0];
    assert_eq!(pass.get("aliases_no_anchor"), Some(&json_u64(1)));
    assert_eq!(pass.get("aliases_diagnosed"), Some(&json_u64(1)));
    assert_eq!(pass.get("aliases_widened"), Some(&json_u64(0)));
    assert_eq!(p.trials.records.len(), 1);
    assert!(p.pins.is_empty() && !p.history.contains_key(&hidden));
    // A later real refutation still gets the full repair order.
    table.roots.get_mut(HEADER).unwrap()[0].units.insert(OTHER);
    assert!(p.step(
        &BTreeMap::from([(hidden, "diagnostic")]),
        2,
        false,
        &live,
        Some(Context { table: &table, rule: &rule })
    ));
    assert_eq!(p.trials.records[1].get("kind").unwrap().as_str(), Some("old_spelling_alias"));
}

#[test]
fn wp521_replan_regenerates_proven_requests_once_and_only_in_the_named_file() {
    let (mut first, mut table) = fixture();
    table.anchors.clear();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let live = BTreeSet::from([MOVING]);
    let reader = Digest([17; 32]);
    let seed = site(FILE, 42, 43);
    let other = b"/src/other.h".as_slice();
    let hidden = site(FILE, 52, 53);
    for (path, lo) in [(FILE, 42), (FILE, 52), (FILE, 62), (other, 52)] {
        table
            .old_names
            .entry(path.to_vec())
            .or_default()
            .insert((lo, lo + 1), BTreeSet::from([(MOVING, MOVING)]));
        table
            .old_readers
            .entry(path.to_vec())
            .or_default()
            .insert((lo, lo + 1), BTreeSet::from([reader]));
    }
    // One of the other physical sites has conflicting route evidence.
    table
        .alias_skips
        .entry(FILE.to_vec())
        .or_default()
        .insert((62, 63), BTreeSet::from(["route_unknown".into()]));
    let add_sites = |p: &mut Projection| {
        let mut names = Proposals::default();
        for at in [hidden.clone(), site(FILE, 62, 63), site(other, 52, 53)] {
            names.observe(at, &[MOVING], Reason::None);
        }
        p.ladders.sites.extend(names.reduce(|_, _| Base { rank: u32::MAX, start: true }).sites);
    };
    add_sites(&mut first);
    let cx = Context { table: &table, rule: &rule };
    let mut blame = blame::Round::default();
    blame.binding(seed.clone(), false);
    blame.sites.get_mut(&seed).unwrap().readers.insert(reader);
    first.observe_judgment(
        1,
        &table,
        &[],
        &live,
        &publication_tests::checked(),
        &publication::Verdict { verify_round: 1, checked: true, ..Default::default() },
        &BTreeSet::new(),
        &mut blame,
        Digest([18; 32]),
    );
    first.step_before_replan(&mut blame, 1, cx, &live);
    assert_eq!(first.trials.records.len(), 2);
    first.remember_writes();
    first.trace.ledger.audit.remove_unjudged();
    first.trace.repairs = first.trials.records;
    let (mut next, _) = fixture();
    add_sites(&mut next);
    next.resume(first.trace);
    next.read_ledger(&table, &live, None, None, 2).unwrap();
    next.replay_writes(cx, &live);
    next.blame.push(json_obj(vec![("verify_round", json_u64(1))]));
    let report = next.report(1, None);
    let pass = &report.get("blame").unwrap().as_array().unwrap()[0];
    assert_eq!(pass.get("aliases_diagnosed"), Some(&json_u64(1)));
    assert_eq!(pass.get("aliases_widened"), Some(&json_u64(1)));
    assert_eq!(next.trials.active_writes().map(|(s, _)| s).collect::<Vec<_>>(), [&seed, &hidden]);
    assert_eq!(next.trials.alias_slots().len(), 1);
    assert_eq!(next.trials.records.len(), 4);
    assert_eq!(
        next.trials.records[1].get("widened_from"),
        next.trials.records[3].get("widened_from")
    );
    assert!(next.pins.is_empty());
}

#[test]
fn wp521_replan_does_not_regenerate_a_refuted_widened_import() {
    const HEADER2: &[u8] = b"/src/decl2.h";
    let (mut first, mut table) = fixture();
    table.anchors.clear();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let live = BTreeSet::from([MOVING, OTHER]);
    let reader = Digest([17; 32]);
    let seed = site(FILE, 42, 43);
    let hidden = site(FILE, 52, 53);
    let other_name = table.names.remove(&HELD).unwrap();
    table.names.insert(OTHER, other_name);
    table.roots.insert(
        HEADER2.to_vec(),
        vec![DeclarationRoot {
            open: 0,
            end: 34,
            sites: BTreeSet::from([(10, 16)]),
            units: BTreeSet::from([OTHER]),
        }],
    );
    table.root_closes.insert(HEADER2.to_vec(), BTreeMap::from([(0, (33, 34))]));
    table
        .old_names
        .entry(FILE.to_vec())
        .or_default()
        .insert((52, 53), BTreeSet::from([(OTHER, OTHER)]));
    table.old_readers.insert(
        FILE.to_vec(),
        BTreeMap::from([
            ((42, 43), BTreeSet::from([reader])),
            ((52, 53), BTreeSet::from([reader])),
        ]),
    );
    let add_sites = |p: &mut Projection| {
        let opening = p.ladders.sites[&site(FILE, 10, 16)].clone();
        p.ladders.sites.insert(site(HEADER2, 10, 16), opening);
        let mut names = Proposals::default();
        names.observe(hidden.clone(), &[OTHER], Reason::None);
        p.ladders.sites.extend(names.reduce(|_, _| Base { rank: u32::MAX, start: true }).sites);
    };
    add_sites(&mut first);
    let cx = Context { table: &table, rule: &rule };
    // Round 1: seed rejected -> direct alias for seed + widened alias for hidden.
    let mut blame1 = blame::Round::default();
    blame1.binding(seed.clone(), false);
    blame1.sites.get_mut(&seed).unwrap().readers.insert(reader);
    first.observe_judgment(
        1,
        &table,
        &[],
        &live,
        &publication_tests::checked(),
        &publication::Verdict { verify_round: 1, checked: true, ..Default::default() },
        &BTreeSet::new(),
        &mut blame1,
        Digest([18; 32]),
    );
    first.step_before_replan(&mut blame1, 1, cx, &live);
    assert_eq!(first.trials.records.len(), 2);
    let hidden_slot = first
        .trials
        .alias_slots()
        .into_iter()
        .find(|slot| matches!(slot, Site::Insert(ins) if ins.path == HEADER2))
        .expect("widened hidden import must have its own slot in HEADER2");
    // Round 2: refute ONLY hidden's widened import slot so cursor spends hidden.
    let mut blame2 = blame::Round::default();
    blame2.binding(hidden_slot, false);
    first.observe_judgment(
        2,
        &table,
        &[],
        &live,
        &publication_tests::checked(),
        &publication::Verdict { verify_round: 2, checked: true, ..Default::default() },
        &BTreeSet::new(),
        &mut blame2,
        Digest([19; 32]),
    );
    first.step_before_replan(&mut blame2, 2, cx, &live);
    let records_before_replan = first.trials.records.len();
    assert_eq!(records_before_replan, 2);
    // Simulate a pin replan: rebuild Trials from scratch and replay writes.
    first.remember_writes();
    first.trace.ledger.audit.remove_unjudged();
    first.trace.repairs = first.trials.records;
    let (mut next, _) = fixture();
    add_sites(&mut next);
    next.resume(first.trace);
    next.read_ledger(&table, &live, None, None, 3).unwrap();
    next.replay_writes(cx, &live);
    next.blame.push(json_obj(vec![("verify_round", json_u64(1))]));
    let report = next.report(1, None);
    let pass = &report.get("blame").unwrap().as_array().unwrap()[0];
    assert_eq!(pass.get("aliases_diagnosed"), Some(&json_u64(1)));
    assert_eq!(pass.get("aliases_widened"), Some(&json_u64(1)));
    assert_eq!(
        next.trials.active_writes().map(|(s, _)| s).collect::<Vec<_>>(),
        vec![&seed],
        "refuted widened import at hidden must not be regenerated across replan"
    );
    assert_eq!(
        next.trials.records.len(),
        records_before_replan + 1,
        "replan may replay seed only, not regenerate a record for hidden"
    );
    assert!(next.pins.is_empty());
}
