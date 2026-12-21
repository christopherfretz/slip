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

#[test]
fn wp523_third_reader_without_route_refutes_alias_and_restores_publishable_control() {
    for harm in [false, true] {
        let (mut p, mut table) = fixture();
        table.anchors.clear();
        assert_eq!(trial(&mut p, &table, "diagnostic"), "old_spelling_alias");
        evidence::isolation::tests::twin(p, table, "old_spelling_alias", 1, harm);
    }
}

#[test]
fn wp523_forwarder_twins_replay_the_same_import() {
    for harm in [false, true] {
        let mut p = plan(Reason::None);
        let mut table = repairs_at_origin();
        table.anchors.clear();
        assert_eq!(trial(&mut p, &table, "diagnostic"), "forwarder");
        evidence::isolation::tests::twin(p, table, "forwarder", 1, harm);
    }
}

pub(in crate::migrate_run::sweep) fn queued_alias() -> (Projection, Physical, Digest) {
    let (mut p, mut table) = fixture();
    table.anchors.clear();
    assert_eq!(trial(&mut p, &table, "diagnostic"), "old_spelling_alias");
    (p, table, MOVING)
}
