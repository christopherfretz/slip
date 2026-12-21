//! Review probes (WP-466 round 4). Not for landing as-is.
use super::*;

/// F11 relabel when the wrapped opening sits in an atomic unit with a
/// sibling whose refutation is repaired by co-location (keys without the
/// wrapped key). The unit undo inside the step loop restores the opening, so
/// it never reaches `affected`; the settled wrap pin must still credit the
/// co-location, not a generic step_back.
#[test]
fn zz_wp466r4_unit_repair_that_restores_a_wrapped_opening_gets_the_credit() {
    let (_, mut table) = shared_opening();
    let mut pass = Sweep::default();
    let sibling = site(FILE, 140, 146);
    for (lo, subjects, unit) in [
        (10, vec![MOVING, OTHER], vec![sibling.clone()]),
        (140, vec![OTHER], vec![]),
        (120, vec![OTHER], vec![]),
    ] {
        pass.proposals.add(Proposal {
            site: site(FILE, lo, lo + 6),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
            subjects,
            unit,
        });
    }
    pass.proposals.observe(site(FILE, 42, 43), &[MOVING], Reason::TagDeclares);
    let mut p = pass.finish(&Offers::default(), &ContestTally::default());
    assert!(p.ladders.sites[&site(FILE, 10, 16)].unit.is_some());
    table.lookups.entry(FILE.to_vec()).or_default().insert(
        140,
        vec![HoldRow {
            class: HoldClass::HDep,
            site: 140,
            holder: Some(UnitRef::Keyed(OTHER)),
            routes: vec![HoldRoute { found: UnitRef::Keyed(MOVING), kind: RouteKind::OrdNs }],
        }],
    );
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let movers = BTreeSet::from([MOVING, OTHER]);
    let failed = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
    assert!(p.step(&failed, 1, false, &movers, Some(Context { table: &table, rule: &rule })));
    assert_eq!(p.trials.pending[&MOVING].0.get("repair").unwrap().as_str(), Some("wrap"));
    let failed = BTreeMap::from([(sibling, "binding")]);
    assert!(p.step(&failed, 2, false, &movers, Some(Context { table: &table, rule: &rule })));
    assert_eq!(p.ladders.sites[&site(FILE, 10, 16)].number(), 0);
    assert!(p.trials.pending.is_empty());
    let rows: Vec<_> = p.evidence.iter().map(|r| (r.get("key").cloned(), r.get("repair").cloned(), r.get("lo").cloned())).collect();
    let pin = p
        .evidence
        .iter()
        .find(|r| r.get("key") == Some(&Value::Str(MOVING.to_string())))
        .unwrap_or_else(|| panic!("no ledger row for MOVING: {rows:?}"));
    assert_ne!(pin.get("repair").unwrap().as_str(), Some("step_back"), "{rows:?}");
    assert_eq!(pin.get("lo"), Some(&json_u64(140)), "{rows:?}");
}

/// "Outermost first for equal starts": a contained block row of the closure
/// that shares the start and has no guards of its own needs no cut. With an
/// ascending sort it is visited first and its missing anchors refuse the wrap.
#[test]
fn zz_wp466r4_contained_row_with_the_same_start_needs_no_guards() {
    let (_, mut table) = shared_opening();
    table.declarations.get_mut(FILE).unwrap().push(Written {
        lo: 25,
        hi: 40,
        keys: BTreeSet::from([MOVING]),
        root_name: Some((10, 16)),
        root_close: Some((90, 91)),
    });
    let row = table.declarations[FILE][0].clone();
    let runs = table.wrap_runs(FILE, &row, &row.keys);
    assert_eq!(runs.map(|r| r.len()), Some(1));
}
