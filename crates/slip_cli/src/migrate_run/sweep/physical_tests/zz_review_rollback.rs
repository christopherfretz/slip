//! Review probe (WP-471 rule C). After a rollback, the replay's next repair is
//! judged against the image it was applied to (the restored one). A site that
//! was confirmed there and is refuted again by the replacement pin must be
//! traced to that pin, exactly as the first time.
use super::*;

#[test]
fn zz_review_replayed_pin_that_breaks_the_same_confirmed_site_is_traced() {
    let mut table = repairs_at_origin();
    // No cross-side route at the origin, so no forwarder there. The holder
    // row at the victim (offset 123) stays and links the victim to MOVING.
    table.lookups.get_mut(FILE).unwrap().remove(&42);
    // A split name family gives a co-location tie for the origin's subject.
    table.names.insert(HELD, table.names[&MOVING].clone());
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let context = Context { table: &table, rule: &rule };
    let mut p = plan(Reason::SpellRejected);
    let origin = site(FILE, 42, 43);
    let victim = site(FILE, 120, 126);
    let movers = BTreeSet::from([MOVING, OTHER]);
    let mut transition = Transition::default();

    // Image 0: the origin is refuted, the victim confirmed.
    p.last_round = 1;
    p.checked_slots.clear();
    p.checked_slots.insert(victim.clone(), SiteAnswer::Confirmed);
    p.blame.push(json_obj(vec![]));
    let batch = Batch {
        failures: BTreeMap::from([(origin.clone(), "diagnostic")]),
        evidence_round: Some(1),
        ..Batch::default()
    };
    assert!(transition.compare(&mut p, &batch.failures, &table, true).is_none());
    assert!(transition.apply(&mut p, &batch, 1, context, &movers));
    assert_eq!(p.trials.records.last().unwrap().get("kind").unwrap().as_str(), Some("wrap"));
    assert_eq!(p.pins, BTreeSet::from([MOVING]));

    // Image 1: the wrap's pin breaks the victim. It is traced and undone;
    // the replay takes the next repair, a co-location that pins MOVING again.
    p.last_round = 2;
    p.checked_slots.clear();
    p.checked_slots.insert(victim.clone(), SiteAnswer::Refuted);
    p.blame.push(json_obj(vec![]));
    let failures = BTreeMap::from([(victim.clone(), "binding")]);
    let replay = transition.compare(&mut p, &failures, &table, true).expect("first rollback");
    assert!(transition.apply(&mut p, &replay, 2, context, &movers));
    assert_eq!(
        p.trials.records.last().unwrap().get("kind").unwrap().as_str(),
        Some("co_location")
    );
    assert_eq!(p.pins, BTreeSet::from([MOVING]));
    assert_eq!(p.ladders.sites[&victim].number(), 1);

    // Image 2 (restored image 0 + the co-location pin): the victim is
    // refuted again, for the same reason. It was confirmed in image 0, the
    // image this pin was applied to.
    p.last_round = 3;
    p.checked_slots.clear();
    p.checked_slots.insert(victim.clone(), SiteAnswer::Refuted);
    p.blame.push(json_obj(vec![]));
    let failures = BTreeMap::from([(victim.clone(), "binding")]);
    let replay = transition.compare(&mut p, &failures, &table, true);
    let pass = p.blame.last().unwrap();
    assert_eq!(
        pass.get("sites_newly_refuted"),
        Some(&json_u64(1)),
        "the victim broken again by the replacement pin is not reported as newly refuted: {pass:?}"
    );
    assert!(replay.is_some(), "the co-location pin that broke the victim again is not undone");
}
