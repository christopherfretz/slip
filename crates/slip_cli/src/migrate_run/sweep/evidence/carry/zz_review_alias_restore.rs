//! Review probe: an accepted non-offer alias import across a restore.
use super::*;

fn stepped(save_before: bool) -> (Projection, Physical, Site) {
    let (table, rule, origin) = alias_table();
    let mut pass = Sweep::default();
    pass.proposals.observe(origin.clone(), &[KEY], Reason::None);
    let open_site = site(b"/file", 10, 16);
    pass.proposals.add(Proposal {
        site: open_site.clone(),
        subjects: vec![KEY],
        rungs: vec![(1, write(b"acme"))],
        unit: vec![],
    });
    let mut p = pass.finish(&Offers::default(), &ContestTally::default());
    if p.ladders.sites[&open_site].number() == 0 {
        assert!(p.ladders.advance(&open_site));
    }
    p.trace.ledger.complete = true;
    p.trace.ledger.previous = Some(super::super::super::tests::image(1, &[]));
    p.last_round = 1;
    if save_before {
        p.save_best(&BTreeSet::new(), &blame::Round::default(), &table, &BTreeSet::new());
        assert!(p.trace.saved.is_some());
    }
    let movers = BTreeSet::from([KEY]);
    assert!(p.step(
        &BTreeMap::from([(origin.clone(), "diagnostic")]),
        1,
        false,
        &movers,
        Some(Context { table: &table, rule: &rule }),
    ));
    let target = p.trials.live_slots().find(|s| matches!(s, Site::Insert(_))).unwrap().clone();
    assert_eq!(p.trace.ledger.audit.elements[0].kind, "old_spelling_alias");
    accept(&mut p, &table);
    if !save_before {
        p.save_best(&BTreeSet::new(), &blame::Round::default(), &table, &BTreeSet::new());
        assert!(p.trace.saved.is_some());
    }
    (p, table, target)
}

fn report(p: &Projection, target: &Site, tag: &str) {
    let e = &p.trace.ledger.audit.elements[0];
    eprintln!(
        "ZZPROBE {tag}: state={} reason={:?} change={:?} target_live={} rung={:?} reapplied={}",
        e.state,
        e.json().get("unavailable_reason"),
        e.change,
        p.trials.live_slots().any(|s| s == target),
        p.ladders.sites.get(target).map(|l| l.number()),
        e.reapplied
    );
}

#[test]
fn zz_review_alias_accepted_after_saved_image_then_terminal_restore() {
    let (mut p, table, target) = stepped(true);
    report(&p, &target, "A before restore");
    assert!(p.select_best(&BTreeSet::new()));
    assert!(p.restored);
    report(&p, &target, "A after restore_best");
    carry(&mut p, &table);
    report(&p, &target, "A after carry");
    let e = &p.trace.ledger.audit.elements[0];
    // Either still applied, or explicitly unavailable with a reason: never accepted-but-absent.
    let applied = p.ladders.sites.get(e.change.as_ref().unwrap()).is_some_and(|l| l.number() != 0);
    assert!(
        (e.state == "accepted" && applied)
            || (e.state == "unavailable" && e.json().get("unavailable_reason").is_some()),
        "accepted alias silently absent after restore"
    );
}

#[test]
fn zz_review_alias_accepted_before_saved_image_survives_terminal_restore() {
    let (mut p, table, target) = stepped(false);
    assert!(p.select_best(&BTreeSet::new()));
    carry(&mut p, &table);
    report(&p, &target, "B after carry");
    let e = &p.trace.ledger.audit.elements[0];
    assert_eq!(e.state, "accepted");
    assert!(p.ladders.sites.get(e.change.as_ref().unwrap()).is_some_and(|l| l.number() != 0));
}
