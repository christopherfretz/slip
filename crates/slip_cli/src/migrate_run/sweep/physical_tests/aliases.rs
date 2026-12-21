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

fn alias_skip(p: &Projection) -> &str {
    let skipped = p.trials.records[0].get("skipped").unwrap().as_array().unwrap();
    let alias = &skipped[2];
    assert_eq!(alias.get("kind").unwrap().as_str(), Some("old_spelling_alias"));
    alias.get("reason").unwrap().as_str().unwrap()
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
    assert_eq!(alias_skip(&p), "same_name_stays");
    let (mut p, _) = fixture();
    table.old_names.clear();
    table.names.remove(&HELD);
    assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin");
    assert_eq!(alias_skip(&p), "no_uneditable_old_name");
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
        assert_eq!(alias_skip(&p), "not_nameable");
    }
    let (mut p, mut table) = fixture();
    table.anchors.clear();
    table.names.get_mut(&MOVING).unwrap().1.spelling.clear();
    assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin");
    assert_eq!(alias_skip(&p), "not_nameable");
}

#[test]
fn wp511_alias_requires_a_direct_landing_and_a_live_moving_subject() {
    for (case, expected) in [
        ("undone", "no_free_anchor"),
        ("pinned", "not_moving_subject"),
        ("other_subject", "not_moving_subject"),
        ("indirect", "not_direct_base"),
    ] {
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
                // The target is still moving, but not for this claim.
                p.ladders.sites.get_mut(&site(FILE, 42, 43)).unwrap().subjects.clear();
            }
            _ => {}
        }
        let reason = if case == "indirect" { "repair" } else { "diagnostic" };
        assert_ne!(trial(&mut p, &table, reason), "old_spelling_alias", "{case}");
        assert_eq!(alias_skip(&p), expected, "{case}");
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
fn wp514_alias_requires_the_targets_live_opening_before_the_use() {
    for (unit, close, expected) in [
        (MOVING, (33, 34), "old_spelling_alias"),
        (OTHER, (33, 34), "hard_pin"),
        (MOVING, (90, 91), "hard_pin"),
    ] {
        let (mut p, mut table) = fixture();
        table.anchors.clear();
        let mut roots = table.roots.remove(HEADER).unwrap();
        roots[0].units = BTreeSet::from([unit]);
        roots[0].end = close.1;
        table.roots.insert(FILE.to_vec(), roots);
        table.root_closes.insert(FILE.to_vec(), BTreeMap::from([(0, close)]));
        assert_eq!(trial(&mut p, &table, "diagnostic"), expected);
        if expected == "hard_pin" {
            assert_eq!(alias_skip(&p), "no_free_anchor");
        }
    }
}

#[test]
fn wp511_same_file_import_must_precede_the_reference() {
    let (mut p, mut table) = fixture();
    table.anchors.clear();
    // The reference at 42 is inside the moving opening. An import
    // following its closing brace at 90 cannot help this lookup.
    let mut roots = table.roots.remove(HEADER).unwrap();
    roots[0].end = 91;
    table.roots.insert(FILE.to_vec(), roots);
    table.root_closes.insert(FILE.to_vec(), BTreeMap::from([(0, (90, 91))]));
    assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin");
    assert!(p.trials.alias_slots().is_empty());
}

#[test]
fn wp511_direct_diagnostic_on_an_atomic_write_is_not_at_base() {
    let (_, mut table) = fixture();
    table.anchors.clear();
    let at = site(FILE, 42, 43);
    let opening = site(HEADER, 10, 16);
    let mut pass = Sweep::default();
    for (site, peer) in [(&at, &opening), (&opening, &at)] {
        pass.proposals.add(Proposal {
            site: site.clone(),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
            subjects: vec![MOVING],
            unit: vec![peer.clone()],
        });
    }
    let mut p = pass.finish(&Offers::default(), &ContestTally::default());
    assert!(p.ladders.sites[&at].unit.is_some());
    assert_eq!(p.ladders.sites[&at].number(), 1);
    assert_eq!(trial(&mut p, &table, "diagnostic"), "hard_pin");
    assert!(p.trials.alias_slots().is_empty());
}

#[test]
fn wp511_moving_name_must_be_a_subject_of_the_refuted_site() {
    let (mut p, mut table) = fixture();
    table.anchors.clear();
    let at = site(FILE, 42, 43);
    // Keep the old-name record and its live opening. Only OTHER is
    // refuted here, and both declarations are moving.
    p.ladders.sites.get_mut(&at).unwrap().subjects = BTreeSet::from([OTHER]);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    p.step(
        &BTreeMap::from([(at, "diagnostic")]),
        1,
        false,
        &BTreeSet::from([MOVING, OTHER]),
        Some(Context { table: &table, rule: &rule }),
    );
    assert!(p.trials.alias_slots().is_empty());
    assert_eq!(p.pins, BTreeSet::from([OTHER]));
}
