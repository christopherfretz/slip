//! A reset can encounter the same key through more than one write.
//! Exercise the callers that classify it and retain the first cause.
use super::*;

fn opening() -> Site {
    site(FILE, 10, 16)
}

fn wrapped() -> (Projection, Physical) {
    let (mut p, table) = shared_opening();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let failed = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
    let movers = BTreeSet::from([MOVING, OTHER]);
    p.survey.openings.insert(opening());
    assert!(p.step(&failed, 1, false, &movers, Some(Context { table: &table, rule: &rule })));
    assert!(p.trials.pending.contains_key(&MOVING));
    assert!(p.trials.preserves(&opening(), &MOVING));
    (p, table)
}

fn refuted(key: Digest) -> withdraw::Refuted {
    withdraw::Refuted { keys: BTreeSet::from([key]), ..Default::default() }
}

#[test]
fn wp506_same_side_pin_replaces_only_its_hold_and_skips_a_withdrawn_key() {
    let (mut p, mut table) = shared_opening();
    let sibling = Digest([4; 32]);
    let movers = BTreeSet::from([MOVING, OTHER, HELD, sibling]);
    p.survey.openings.insert(opening());
    Arc::make_mut(&mut p.ladders.sites.get_mut(&opening()).unwrap().subjects).insert(sibling);
    p.pins.insert(MOVING);
    p.hold_ties(&table, &movers, 1);
    assert_eq!(shared_writes(&p.held).collect::<Vec<_>>(), [OTHER, sibling]);

    // Exercise the full mover set that undo_pinned passes to hold_ties.
    // The new identity tie reaches an old reset and a withdrawn key.
    // Only the former becomes a pin. The independent reset keeps its cause.
    table.tie(MOVING, OTHER);
    table.tie(OTHER, HELD);
    p.withdrawal.entities.insert(HELD);
    p.hold_ties(&table, &movers, 2);
    assert_eq!(p.pins, BTreeSet::from([MOVING, OTHER]));
    assert_eq!(p.withdrawal.entities, BTreeSet::from([HELD]));
    assert_eq!(p.held.keys().copied().collect::<Vec<_>>(), [sibling]);
    assert_eq!(p.held[&sibling].pin, Some(MOVING));
    assert_eq!(p.held[&sibling].site, opening());
    assert_eq!(p.evidence.len(), 1);
    assert_eq!(p.evidence[0].get("key"), Some(&Value::Str(OTHER.to_string())));
    assert_eq!(p.evidence[0].get("reason").and_then(Value::as_str), Some("same_side"));
}

#[test]
fn wp465_later_pin_replaces_a_shared_hold_even_at_base_verified() {
    let (mut p, _) = shared_opening();
    p.survey.openings.insert(opening());
    let table = Physical::default();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Some(Context { table: &table, rule: &rule });
    let movers = BTreeSet::from([MOVING, OTHER]);
    let fail = |lo| BTreeMap::from([(site(FILE, lo, lo + 1), "binding")]);
    assert!(p.step(&fail(42), 1, false, &movers, cx));
    assert_eq!(p.held[&OTHER].pin, Some(MOVING));
    assert_eq!(shared_writes(&p.held).collect::<Vec<_>>(), [OTHER]);
    assert!(p.step(&fail(60), 2, false, &movers, cx));
    assert!(p.ladders.sites.values().all(|l| l.number() == 0));
    let winner = Winner {
        carried: None,
        set_id: Digest([4; 32]),
        set: EditSet::original_image(Digest([5; 32]), Digest([6; 32])),
        final_image: None,
        sites: BTreeSet::new(),
        rejected: None,
    };
    let held = std::mem::take(&mut p.held);
    let result = p.finish(
        Some(winner),
        "base_verified",
        Counts::default(),
        None,
        (None, vec![]),
        &table,
        &movers,
        held,
        0,
        1,
    );
    assert_eq!(result.pins, movers);
    assert_eq!(result.pins.len() + result.held.len() + result.withdrawn.len(), 2);
    assert_eq!(result.report.get("shared_writes"), Some(&Value::Array(vec![])));
    let pins = result.report.get("pins").unwrap().as_array().unwrap();
    assert_eq!(pins.len(), 2);
    assert_eq!(pins[1].get("key"), Some(&Value::Str(OTHER.to_string())));
    assert_eq!(pins[1].get("verify_round"), Some(&json_u64(2)));
}

#[test]
fn wp465_two_resets_keep_the_first_site_and_pin_only_for_the_sibling() {
    let mut pass = Sweep::default();
    for (lo, key) in [(10, MOVING), (120, HELD)] {
        pass.proposals.add(Proposal {
            site: site(FILE, lo, lo + 6),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
            subjects: vec![key, OTHER],
            unit: vec![],
        });
    }
    // Two independent pins in the same judgment undo both writes.
    // Neither pin owns a shared hold, and the second reset cannot
    // overwrite the explanation for their common sibling.
    let mut p = pass.finish(&Offers::default(), &ContestTally::default());
    let movers = BTreeSet::from([MOVING, OTHER, HELD]);
    p.pins.extend([MOVING, HELD]);
    p.undo_pinned(1, &BTreeMap::new(), BTreeMap::new(), None, &movers);
    assert!(p.ladders.sites.values().all(|l| l.number() == 0));
    assert_eq!(shared_writes(&p.held).collect::<Vec<_>>(), [OTHER]);
    assert_eq!(p.held[&OTHER].site, opening());
    assert_eq!(p.held[&OTHER].pin, Some(MOVING));
}

#[test]
fn wp465_held_slot_does_not_withdraw_an_independent_write() {
    let (mut p, mut table) = shared_opening();
    let movers = BTreeSet::from([MOVING, OTHER, HELD]);
    // The reset holds OTHER. Its slot must not start a fresh withdrawal
    // through the identity tie to a different, still selected write.
    let independent = site(FILE, 120, 126);
    p.ladders.sites.get_mut(&independent).unwrap().subjects = BTreeSet::from([HELD]).into();
    table.tie(OTHER, HELD);
    p.pins.insert(MOVING);
    p.undo_pinned(1, &BTreeMap::new(), BTreeMap::new(), None, &movers);
    p.base_only(&movers, &BTreeMap::new(), &Physical::default());
    assert_eq!(p.held[&OTHER].pin, Some(MOVING));
    let verdict = publication::Verdict { verify_round: 2, ..Default::default() };
    assert!(!p.withdraw(&[], &verdict, &table, &movers, 1, refuted(OTHER)));
    assert!(!p.withdrawal.active());
    assert!(p.withdrawal.entities.is_empty());
    assert_eq!(p.ladders.sites[&independent].number(), 1);
}

#[test]
fn wp465_withdrawn_key_cannot_reappear_in_the_winning_holds() {
    let (mut p, _) = shared_opening();
    let movers = BTreeSet::from([MOVING, OTHER]);
    p.pins.insert(MOVING);
    p.survey.openings.insert(opening());
    p.hold_ties(&Physical::default(), &movers, 1);
    assert_eq!(
        p.base_only(&movers, &BTreeMap::new(), &Physical::default())[&OTHER].pin,
        Some(MOVING)
    );
    // Exercise the final filter with a withdrawal recorded after the
    // reset. It must exclude both the saved cause and the base site.
    p.withdrawal.entities.insert(OTHER);
    assert!(p.base_only(&movers, &BTreeMap::new(), &Physical::default()).is_empty());
}

#[test]
fn wp465_reset_through_a_tie_holds_only_the_live_unpinned_member() {
    let (mut p, mut table) = wrapped();
    let [withdrawn, inactive] = [4, 5].map(|n| Digest([n; 32]));
    let movers = BTreeSet::from([MOVING, OTHER, HELD, withdrawn]);
    // A tentative wrap does not seed the hard-pin closure. Its key
    // is reached through the opening reset by the other member.
    table.tie(MOVING, HELD);
    table.tie(HELD, withdrawn);
    table.tie(withdrawn, inactive);
    p.withdrawal.entities.insert(withdrawn);
    assert!(p.repair_recheck(RecheckFailure::Unit(OTHER), &table, &movers, Some(2)));
    assert_eq!(p.pins, BTreeSet::from([MOVING, OTHER]));
    assert_eq!(p.withdrawal.entities, BTreeSet::from([withdrawn]));
    assert_eq!(shared_writes(&p.held).collect::<Vec<_>>(), [HELD]);
    assert_eq!(p.held[&HELD].pin, Some(OTHER));
    assert_eq!(p.held[&HELD].site, opening());
}

#[test]
fn wp465_slot_withdrawal_tied_to_pending_wrap_never_supplies_a_pin() {
    let (mut p, mut table) = wrapped();
    let movers = BTreeSet::from([MOVING, OTHER, HELD]);
    table.tie(HELD, MOVING);
    Arc::make_mut(&mut p.ladders.sites.get_mut(&opening()).unwrap().subjects).insert(HELD);
    let verdict = publication::Verdict { verify_round: 2, ..Default::default() };
    assert!(p.withdraw(&[], &verdict, &table, &movers, 1, refuted(HELD)));
    assert!(p.held.is_empty());
    assert_eq!(p.withdrawal.entities, BTreeSet::from([HELD, OTHER]));
    assert_eq!(p.pins, BTreeSet::from([MOVING]));
    assert!(p.trials.pending.is_empty());
}

#[test]
fn wp465_preserved_wrap_subject_cannot_lend_its_pin_to_a_reset() {
    let (mut p, table) = wrapped();
    let movers = BTreeSet::from([MOVING, OTHER, HELD]);
    Arc::make_mut(&mut p.ladders.sites.get_mut(&opening()).unwrap().subjects).insert(HELD);
    p.pins.insert(OTHER);
    // MOVING sorts first, but its wrapped declaration survived this
    // opening. Only OTHER can explain why the opening returned to base.
    let roots = p.pins.clone();
    p.close_writes(&BTreeMap::new(), &table, &movers, roots);
    assert_eq!(p.ladders.sites[&opening()].number(), 0);
    assert_eq!(shared_writes(&p.held).collect::<Vec<_>>(), [HELD]);
    assert_eq!(p.held[&HELD].pin, Some(OTHER));
    assert_eq!(p.held[&HELD].site, opening());
}

#[test]
fn wp465_a_file_root_reached_again_by_a_pin_keeps_its_withdrawal() {
    let (mut p, mut table) = shared_opening();
    p.survey.openings.insert(opening());
    let movers = BTreeSet::from([MOVING, OTHER]);
    p.pins.insert(MOVING);
    table.declarations.get_mut(FILE).unwrap()[0].keys.insert(OTHER);
    let files = BTreeMap::from([(FILE, BTreeSet::from([HELD]))]);
    let (keys, removed, affected) = p.close_writes(&files, &table, &movers, p.pins.clone());
    assert_eq!(removed, 2);
    assert_eq!(affected, BTreeSet::from([FILE]));
    assert_eq!(keys, BTreeSet::from([OTHER]));
    assert!(p.held.is_empty());
}

#[test]
fn wp465_unwritten_root_without_a_ladder_keeps_only_live_unaccounted_keys() {
    use slip_reduce::fold::DeclarationRoot;
    let mut p = Projection::default();
    let absent = Digest([8; 32]);
    let movers = BTreeSet::from([MOVING, OTHER, HELD]);
    p.pins.insert(MOVING);
    p.withdrawal.entities.insert(HELD);
    // No proposal was emitted for this opening. An edit at the same
    // offsets in another file cannot supply its missing root write.
    let json = slip_model::json::parse(include_bytes!(
        "../../../../../slip_model/tests/golden/editset.json"
    ))
    .unwrap();
    let mut set = EditSet::from_json(&json).unwrap();
    set.edits.truncate(1);
    let write = &set.edits[0];
    let path = set.files[write.file as usize].path.clone();
    assert_ne!(path, FILE);
    let at = (write.lo, write.hi);
    let root = DeclarationRoot {
        open: 0,
        end: 60,
        sites: BTreeSet::from([at]),
        units: BTreeSet::from([MOVING, OTHER, HELD, absent]),
    };
    let mut table = Physical::default();
    table.roots.insert(path, vec![root.clone()]);
    assert!(Projection::unchanged_declarations(&table, &set).is_empty());
    table.roots.insert(FILE.to_vec(), vec![root]);
    let unchanged = Projection::unchanged_declarations(&table, &set);
    let kept = p.base_only(&movers, &unchanged, &table);
    assert_eq!(kept.keys().copied().collect::<Vec<_>>(), [OTHER]);
    assert_eq!(kept[&OTHER].site, site(FILE, at.0, at.1));
    assert_eq!(kept[&OTHER].pin, None);
    assert_eq!(kept[&OTHER].reason, "base");
}

fn body_opening() -> (Physical, EditSet) {
    use slip_model::migrate::body::{BodyUse, Delivery};
    use slip_reduce::fold::{Body, DeclarationRoot};
    let json = slip_model::json::parse(include_bytes!(
        "../../../../../slip_model/tests/golden/editset.json"
    ))
    .unwrap();
    let mut set = EditSet::from_json(&json).unwrap();
    set.edits.truncate(1);
    let write = &set.edits[0];
    let path = set.files[write.file as usize].path.clone();
    let range = Range { path, lo: write.lo, hi: write.hi };
    let mut body = Body::default();
    body.observations.insert(BodyUse {
        lo: range.lo,
        hi: range.hi,
        replacement: (range.lo, range.hi),
        name: "DEFINE".into(),
        invocation: FILE.to_vec(),
        offset: 40,
        line: 3,
        column: 1,
        names: BTreeSet::new(),
        delivery: Delivery::Opening(BTreeSet::from([MOVING])),
    });
    let mut table = Physical::default();
    table.bodies.sites.insert(range, body);
    table.roots.insert(
        FILE.to_vec(),
        vec![DeclarationRoot {
            open: 40,
            end: 60,
            sites: BTreeSet::from([(40, 46)]),
            units: BTreeSet::from([MOVING]),
        }],
    );
    (table, set)
}

#[test]
fn wp468_body_opening_requires_a_reduced_unrefused_write() {
    let (mut table, mut set) = body_opening();
    let held = BTreeMap::from([(MOVING, site(FILE, 40, 46))]);
    assert!(Projection::unchanged_declarations(&table, &set).is_empty());
    table.bodies.sites.values_mut().next().unwrap().reason = Some("physical_stay".into());
    assert_eq!(Projection::unchanged_declarations(&table, &set), held);
    table.bodies.sites.values_mut().next().unwrap().reason = None;
    let (range, body) = table.bodies.sites.pop_first().unwrap();
    for other in [
        Range { path: b"/other.h".to_vec(), ..range.clone() },
        Range { lo: range.lo + 1, ..range.clone() },
        Range { hi: range.hi - 1, ..range.clone() },
    ] {
        table.bodies.sites.insert(other, body.clone());
        assert_eq!(Projection::unchanged_declarations(&table, &set), held);
        table.bodies.sites.clear();
    }
    table.bodies.sites.insert(range, body);
    set.edits.clear();
    assert_eq!(Projection::unchanged_declarations(&table, &set), held);
}

#[test]
fn wp468_body_opening_requires_the_exact_invocation_and_delivery() {
    use slip_model::migrate::body::Delivery;
    let (mut table, set) = body_opening();
    let held = BTreeMap::from([(MOVING, site(FILE, 40, 46))]);
    let opening = Delivery::Opening(BTreeSet::from([MOVING]));
    for (path, offset, delivery) in [
        (b"/other.cpp".as_slice(), 40, opening.clone()),
        (FILE, 41, opening),
        (FILE, 40, Delivery::Declarator(BTreeSet::from([MOVING]))),
    ] {
        let rows = &mut table.bodies.sites.values_mut().next().unwrap().observations;
        let mut row = rows.pop_first().unwrap();
        row.invocation = path.to_vec();
        row.offset = offset;
        row.delivery = delivery;
        rows.insert(row);
        assert_eq!(Projection::unchanged_declarations(&table, &set), held);
    }
}

#[test]
fn wp468_body_opening_preserves_sibling_keys_and_other_openings() {
    use slip_reduce::fold::DeclarationRoot;
    let (mut table, set) = body_opening();
    table.roots.get_mut(FILE).unwrap()[0].units.insert(OTHER);
    let mut held = BTreeMap::from([(OTHER, site(FILE, 40, 46))]);
    assert_eq!(Projection::unchanged_declarations(&table, &set), held);
    table.roots.get_mut(FILE).unwrap().push(DeclarationRoot {
        open: 80,
        end: 100,
        sites: BTreeSet::from([(80, 86)]),
        units: BTreeSet::from([MOVING]),
    });
    held.insert(MOVING, site(FILE, 80, 86));
    assert_eq!(Projection::unchanged_declarations(&table, &set), held);
}

#[test]
fn wp489_selected_reference_releases_a_refused_opening_only_when_written() {
    let (table, mut set) = body_opening();
    let movers = BTreeSet::from([MOVING]);
    let reference = site(b"/a.cpp", 10, 16);
    let opening = site(FILE, 40, 46);
    let mut pass = Sweep::default();
    pass.proposals.observe(reference, &[MOVING], Reason::None);
    pass.proposals.observe(opening.clone(), &[MOVING], Reason::StayNotHonoured);
    pass.proposals.add(Proposal {
        site: site(b"/other.cpp", 80, 86),
        rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
        subjects: vec![MOVING],
        unit: vec![],
    });
    let mut p = pass.finish(&Offers::default(), &ContestTally::default());
    let unchanged = Projection::unchanged_declarations(&table, &set);
    assert!(p.base_only(&movers, &unchanged, &table).is_empty());

    // Without the definition write the same selected use cannot release
    // the declaration. Its refusal outranks the earlier plain reference.
    set.edits.clear();
    let unchanged = Projection::unchanged_declarations(&table, &set);
    let held = p.base_only(&movers, &unchanged, &table);
    assert_eq!(held[&MOVING].site, opening);
    assert_eq!(held[&MOVING].reason, "stay_not_honoured");
    assert_eq!(held[&MOVING].pin, None);
}
