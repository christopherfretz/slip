//! Review probes (WP-466 round 2). Not for landing as-is.
use super::*;

/// A live wrap is settled away when another member's pin returns the opening
/// to base. The wrapped key stays pinned (the opening is base), but its record
/// still says "wrap" although no wrap text is in the image.
#[test]
fn zz_wp466_settled_wrap_still_reports_its_pin_as_wrap() {
    let (mut p, table) = shared_opening();
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Some(Context { table: &table, rule: &rule });
    let movers = BTreeSet::from([MOVING, OTHER]);
    let opening = site(FILE, 10, 16);
    let failed = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
    assert!(p.step(&failed, 1, false, &movers, cx));
    let failed = BTreeMap::from([(site(FILE, 60, 61), "binding")]);
    assert!(p.step(&failed, 2, false, &movers, cx));
    assert_eq!(p.ladders.sites[&opening].number(), 0);
    assert!(p.ladders.sites.iter().all(|(s, l)| !matches!(s, Site::Insert(_)) || l.number() == 0));
    assert!(p.pins.contains(&MOVING));
    let pending = p.trials.pending.get(&MOVING).map(|(v, _)| v.get("repair").unwrap().as_str().unwrap().to_owned());
    eprintln!("MOVING pending record repair = {pending:?}; evidence = {:?}", p.evidence);
    assert_eq!(pending, None, "a settled wrap's pin is still pending as 'wrap'");
}

/// Two live wraps close over the same key (a declaration and the definition
/// of one class in two openings). Withdrawing one must keep the pin that the
/// other live wrap still needs (repairs.rs guard on other wraps' closures).
#[test]
fn zz_wp466_withdrawn_wrap_keeps_a_pin_another_live_wrap_needs() {
    let mut table = Physical::default();
    let mut rows = Vec::new();
    let mut anchors = BTreeMap::new();
    for base in [0u64, 200] {
        rows.push(Written {
            lo: base + 25,
            hi: base + 51,
            keys: BTreeSet::from([MOVING]),
            root_name: Some((base + 10, base + 16)),
            root_close: Some((base + 90, base + 91)),
        });
        anchors.insert((base + 25, base + 51), Some((base + 28, base + 50)));
    }
    table.declarations.insert(FILE.to_vec(), rows);
    table.anchors.insert(FILE.to_vec(), anchors);
    let mut pass = Sweep::default();
    for lo in [10, 210] {
        pass.proposals.add(Proposal {
            site: site(FILE, lo, lo + 6),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
            subjects: vec![MOVING],
            unit: vec![],
        });
    }
    pass.proposals.observe(site(FILE, 42, 43), &[MOVING], Reason::TagDeclares);
    pass.proposals.observe(site(FILE, 242, 243), &[MOVING], Reason::TagDeclares);
    let mut p = pass.finish(&Offers::default(), &ContestTally::default());
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Some(Context { table: &table, rule: &rule });
    let movers = BTreeSet::from([MOVING, OTHER]);
    let failed = BTreeMap::from([
        (site(FILE, 42, 43), "diagnostic"),
        (site(FILE, 242, 243), "diagnostic"),
    ]);
    assert!(p.step(&failed, 1, false, &movers, cx));
    let kinds: Vec<_> =
        p.trials.records.iter().map(|r| r.get("kind").unwrap().as_str().unwrap().to_owned()).collect();
    assert_eq!(kinds, vec!["wrap".to_owned(), "wrap".to_owned()], "{kinds:?}");
    assert_eq!(p.pins, BTreeSet::from([MOVING]));
    assert_eq!(p.ladders.sites[&site(FILE, 10, 16)].number(), 1);
    assert_eq!(p.ladders.sites[&site(FILE, 210, 216)].number(), 1);
    // Refute only the first wrap's halves.
    let mut rejected: BTreeMap<_, _> = p
        .ladders
        .sites
        .iter()
        .filter(|(s, l)| matches!(s, Site::Insert(i) if i.at < 100) && l.number() == 1)
        .map(|(s, _)| (s.clone(), "diagnostic"))
        .collect();
    assert_eq!(rejected.len(), 2);
    assert!(p.trials.rejected_trials(&mut p.ladders, &mut rejected, &mut p.pins));
    assert!(p.pins.contains(&MOVING), "the second live wrap's pin was dropped");
    assert!(p.trials.pending.contains_key(&MOVING));
    assert!(p.trials.preserves(&site(FILE, 210, 216), &MOVING));
}
