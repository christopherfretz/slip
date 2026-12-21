use super::*;

fn request(n: u64) -> Site {
    site(b"/reader", 10 * n, 10 * n + 1)
}

fn at(place: &Site) -> blame::Round {
    let mut result = blame::Round::default();
    let row = result.sites.entry(place.clone()).or_default();
    row.readers.insert(THIRD);
    row.counts.insert((THIRD, blame::Vote::Diagnostic), 1);
    result
}

fn control(run: &mut Run, place: &Site) {
    let ledger = &mut run.p.trace.ledger;
    let base = ledger.previous.as_mut().unwrap();
    base.accepted.remove(&THIRD);
    base.rejected.insert(THIRD);
    let origin = Origin::of(&Source::Site(place.clone()), &run.p.ladders);
    ledger.audit.signals.insert((1, origin), at(place).sites.remove(place).unwrap());
}

#[test]
fn wp534_helpful_directive_gets_the_first_isolated_trial_before_an_unproven_sibling() {
    let (mut run, slots) = pairs(3, false);
    let useful = request(2);
    control(&mut run, &useful);
    // The reader of all three directives still fails. Only the middle
    // insertion gained a refutation. The last cleared its own requester.
    let (_, more) = run.judge_votes(&[THIRD], None, &[], at(&slots[1]));
    assert!(more);
    assert!(run.writes().is_empty());
    assert_eq!(run.elements()[1].state, "refuted");
    assert_eq!(run.elements()[1].harmed, BTreeSet::from([THIRD]));
    assert!(run.elements()[0].signals.helped.is_empty());
    assert_eq!(run.elements()[2].signals.helped, BTreeSet::from([THIRD]));
    assert!(run.judge_votes(&[THIRD], None, &[], at(&useful)).1);
    assert_eq!(run.p.trace.ledger.audit.pending, [2]);
    assert_eq!(run.writes().keys().collect::<Vec<_>>(), [&slots[2]]);
    assert!(run.judge(&[THIRD]).1);
    assert_eq!(run.elements()[2].state, "accepted");
    assert_eq!(run.elements()[2].reapplied, 1);
    assert_eq!(run.p.trace.ledger.audit.pending, [0]);
    assert!(!run.judge(&[]).1);
    assert!(!run.writes().contains_key(&slots[1]));
}

#[test]
fn wp534_previously_accepted_reader_becomes_harm_in_the_isolated_trial() {
    let (run, _) = pairs(1, false);
    twin(run.p, run.table, "directive_pair", 1, true);
    // One reader helped cannot pay for another reader lost. Equal counts
    // force the isolated verdict to decide this case.
    let (mut run, _) = pairs(1, false);
    let ledger = &mut run.p.trace.ledger;
    let before = ledger.previous.as_mut().unwrap();
    before.accepted.remove(&OTHER);
    before.rejected.insert(OTHER);
    ledger.audit.elements[0].signals.helped.insert(OTHER);
    assert!(run.judge(&[THIRD]).1);
    assert!(run.judge(&[OTHER]).1);
    assert!(run.judge(&[THIRD]).1);
    let e = &run.elements()[0];
    assert_eq!(e.harmed, BTreeSet::from([THIRD]));
    assert_eq!(e.signals.helped, BTreeSet::from([OTHER]));
    assert_eq!(e.state, "refuted");
    assert!(run.writes().is_empty());
}

#[test]
fn wp534_old_reference_to_a_changed_name_can_refute_anotherwise_helpful_alias() {
    use slip_model::designator::{Designator, DesignatorHow};
    use slip_model::keys::Name;
    use slip_model::migrate::{HoldClass, HoldRoute, HoldRow, RouteKind, UnitRef};
    for case in ["entity", "overload", "lookup", "directive", "other_scope", "holder"] {
        let (mut p, table, key) = physical_tests::aliases::queued_alias();
        let origin = site(b"/src/n.cpp", 42, 43);
        let peer = site(b"/src/n.cpp", 48, 49);
        let mut offers = Proposals::default();
        offers.observe(peer.clone(), &[OTHER], Reason::None);
        p.ladders.sites.extend(offers.reduce(|_, _| Base { rank: 0, start: true }).sites);
        let mut run = Run::new(p, table);
        control(&mut run, &origin);
        let path = b"/src/n.cpp".to_vec();
        match case {
            "entity" => {
                run.table
                    .old_names
                    .entry(path)
                    .or_default()
                    .insert((48, 49), BTreeSet::from([(key, KEY)]));
            }
            "overload" | "other_scope" => {
                for id in [key, OTHER] {
                    let scope = if case == "other_scope" && id == OTHER {
                        b"elsewhere".to_vec()
                    } else {
                        b"legacy".to_vec()
                    };
                    let name = Designator {
                        scope: vec![],
                        name: Name::Identifier(b"pick".to_vec()),
                        spelling: b"pick".to_vec(),
                        how: DesignatorHow::Declared,
                    };
                    run.table.names.insert(id, (vec![scope], name));
                }
            }
            _ => {
                let found = if case == "lookup" { key } else { OTHER };
                let kind = if case == "directive" {
                    RouteKind::OrdUdir { directives: vec![UnitRef::Keyed(key)] }
                } else {
                    RouteKind::OrdNs
                };
                let row = HoldRow {
                    class: HoldClass::HRo,
                    site: 48,
                    holder: Some(UnitRef::Keyed(key)),
                    routes: vec![HoldRoute { found: UnitRef::Keyed(found), kind }],
                };
                run.table.lookups.entry(path).or_default().insert(48, vec![row]);
            }
        }
        let (_, more) = run.judge_votes(&[THIRD], None, &[], at(&peer));
        let harm = !matches!(case, "other_scope" | "holder");
        assert_eq!(more, harm, "{case}");
        let alias = &run.elements()[0];
        assert_eq!(alias.harmed.contains(&THIRD), harm, "{case}");
        assert_eq!(alias.signals.helped.contains(&THIRD), !harm, "{case}");
        assert_eq!(alias.state, if harm { "refuted" } else { "accepted" }, "{case}");
    }
}

#[test]
fn wp534_replacing_one_finding_at_the_same_site_is_harm() {
    let (mut run, _) = pairs(1, false);
    let site = request(0);
    control(&mut run, &site);
    let mut votes = at(&site);
    let key = (1, Origin::of(&Source::Site(site.clone()), &run.p.ladders));
    let before = run.p.trace.ledger.audit.signals.get_mut(&key).unwrap();
    before.counts = BTreeMap::from([((THIRD, blame::Vote::Finding(KEY)), 1)]);
    votes.sites.get_mut(&site).unwrap().counts =
        BTreeMap::from([((THIRD, blame::Vote::Finding(OTHER)), 1)]);
    assert!(run.judge_votes(&[THIRD], None, &[], votes).1);
    assert_eq!(run.elements()[0].harmed, BTreeSet::from([THIRD]));
}

#[test]
fn wp534_an_unchanged_vote_is_never_help() {
    let (mut run, _) = pairs(1, false);
    let place = request(0);
    control(&mut run, &place);
    run.p.trace.ledger.audit.elements[0].signals.helped.insert(THIRD);
    run.judge_votes(&[THIRD], None, &[], at(&place));
    assert!(run.elements()[0].signals.helped.is_empty());
}

#[test]
fn wp534_projecting_a_diagnostic_to_the_request_is_not_another_refutation() {
    // The same old call fails in both images. On the trial image only,
    // the route also charges the import's requester (WP-517).
    for new_diagnostic in [false, true] {
        let (mut run, slots) = pairs(1, false);
        let requester = request(0);
        let original = request(1);
        control(&mut run, &original);
        let vote = (THIRD, blame::Vote::Diagnostic);
        let mut trial = blame::Round::default();
        trial.repair_vote(&requester, &BTreeSet::from([THIRD]));
        trial
            .routes
            .entry(slots[0].clone())
            .or_default()
            .entry(THIRD)
            .or_default()
            .insert(original.clone());
        trial
            .sites
            .entry(original)
            .or_default()
            .counts
            .insert(vote, 1 + usize::from(new_diagnostic));
        run.judge_votes(&[THIRD], None, &[], trial);
        assert_eq!(run.elements()[0].harmed.contains(&THIRD), new_diagnostic);
    }
}
