//! Review probes (WP-466 round 3). Not for landing as-is.
use super::*;

fn wrapped() -> (Projection, Physical) {
    let (mut p, table) = shared_opening();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let movers = BTreeSet::from([MOVING, OTHER]);
    let failed = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
    assert!(p.step(&failed, 1, false, &movers, Some(Context { table: &table, rule: &rule })));
    assert_eq!(p.trials.records[0].get("kind").unwrap().as_str(), Some("wrap"));
    (p, table)
}

/// After a settle the key stays pinned (spec). Is it still listed in the
/// report's pin ledger (`pins` = evidence)?
#[test]
fn zz_wp466_settled_wrap_pin_keeps_a_ledger_row() {
    let (mut p, table) = wrapped();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let movers = BTreeSet::from([MOVING, OTHER]);
    let failed = BTreeMap::from([(site(FILE, 60, 61), "binding")]);
    assert!(p.step(&failed, 2, false, &movers, Some(Context { table: &table, rule: &rule })));
    assert!(p.pins.contains(&MOVING));
    let listed: Vec<_> = p.evidence.iter().filter_map(|r| r.get("key").and_then(Value::as_str).map(str::to_owned)).collect();
    eprintln!("pins={:?} evidence keys={listed:?}", p.pins);
    assert!(listed.contains(&MOVING.to_string()), "pinned MOVING has no ledger row: {listed:?}");
}

/// A refutation at the same offsets in ANOTHER file is not inside the opening.
#[test]
fn zz_wp466_refutation_in_another_file_keeps_the_wrap() {
    let (mut p, _table) = wrapped();
    let mut rejected = BTreeMap::from([(site(b"/src/other.cpp", 42, 43), "binding")]);
    assert!(!p.trials.rejected_trials(&mut p.ladders, &mut rejected, &mut p.pins));
    assert!(p.trials.preserves(&site(FILE, 10, 16), &MOVING));
    assert!(p.pins.contains(&MOVING));
}

/// A refutation after the closing brace is not inside the opening.
#[test]
fn zz_wp466_refutation_after_the_close_keeps_the_wrap() {
    let (mut p, _table) = wrapped();
    let mut rejected = BTreeMap::from([(site(FILE, 120, 126), "binding")]);
    assert!(!p.trials.rejected_trials(&mut p.ladders, &mut rejected, &mut p.pins));
    assert!(p.trials.preserves(&site(FILE, 10, 16), &MOVING));
}
