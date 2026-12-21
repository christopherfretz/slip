use super::*;
use crate::migrate_run::UnitTrack;
use slip_reduce::ladder::{Piece, Proposal};

#[test]
fn wp541_twenty_requests_share_one_decided_pin_even_after_replanning() {
    let (table, ladders) = fixture();
    let mut audit = Audit::default();
    let (tracks, mut file) = retry_inputs();
    audit.control_inputs(&tracks, &[]);
    for i in 0..20 {
        let id = propose(&mut audit, &table, &ladders, 1, at(i), A);
        assert_eq!(id, 0);
        assert!(audit.adoptable(id));
    }
    assert_eq!(audit.pending, [0]);
    assert_eq!(audit.elements[0].requesters.len(), 20);
    audit.pending.clear();
    audit.elements[0].state = "reverted";
    audit.elements[0].harmed.insert(FIRST);
    file.path = b"/input".to_vec();
    audit.control_inputs(&tracks, &[file]);
    let id = propose(&mut audit, &table, &ladders, 2, at(21), PEER);
    assert_eq!(id, 0);
    assert!(!audit.adoptable(id));
    assert_eq!(audit.elements[0].requesters.len(), 21);
    assert!(audit.pending.is_empty());
    assert_eq!(propose(&mut audit, &table, &ladders, 2, at(21), B), 1);
}

pub(in super::super) fn retry_inputs() -> ([UnitTrack; 1], OverlayFile) {
    let tracks = [UnitTrack {
        observer: FIRST,
        inputs: BTreeSet::from([b"/input".to_vec()]),
        pending_sites: None,
        main_path: vec![],
        round0_status: Status::Ok,
        refusal_reasons: BTreeSet::new(),
        proposed_edits_last_round: false,
        survey_indeterminate: BTreeMap::new(),
        paired_routes: 0,
        udir_witness: BTreeMap::new(),
        rounds: vec![],
    }];
    let file = OverlayFile {
        path: b"/other".to_vec(),
        pre: Content { size: 1, content: A },
        post: Content { size: 1, content: B },
        spans: vec![],
    };
    (tracks, file)
}

#[test]
fn wp541_same_text_two_anchors_and_changed_reader_only_once() {
    let (p, table, _) = physical_tests::aliases::queued_alias();
    let mut ladders = p.ladders;
    let mut audit = Audit::default();
    let alias = p.trace.ledger.audit.elements[0].change.clone().unwrap();
    let Site::Insert(mut other) = alias.clone() else { unreachable!() };
    other.at += 1;
    let twin = Site::Insert(other);
    ladders.sites.insert(twin.clone(), ladders.sites[&alias].clone());
    let request = |a: &mut Audit, slot: &Site, round| {
        a.propose_write(
            round,
            &Source::Site(at(round)),
            "old_spelling_alias",
            &BTreeSet::new(),
            &BTreeSet::new(),
            &Value::Null,
            &table,
            &ladders,
            Some(slot),
            None,
            BTreeSet::new(),
        )
    };
    let (tracks, mut file) = retry_inputs();
    audit.control_inputs(&tracks, &[]);
    assert_eq!(request(&mut audit, &alias, 1), 0);
    assert_eq!(request(&mut audit, &twin, 1), 1);
    assert_eq!(audit.pending, [0, 1]);
    audit.pending.clear();
    for state in ["reverted", "withdrawn", "refuted"] {
        audit.elements[0].state = state;
        audit.elements[0].harmed.insert(FIRST);
        audit.control_inputs(&tracks, std::slice::from_ref(&file));
        assert_eq!(request(&mut audit, &alias, 2), 0);
        assert!(!audit.adoptable(0));
        assert!(audit.pending.is_empty());
    }
    file.path = b"/input".to_vec();
    audit.control_inputs(&tracks, &[file]);
    assert_eq!(request(&mut audit, &alias, 3), 0);
    assert_eq!(audit.pending, [0]);
    assert!(audit.adoptable(0));
    let mut previous = image(3, &[]);
    previous.accepted.insert(FIRST);
    let mut rejected = image(4, &[]);
    rejected.rejected.insert(FIRST);
    rejected.refuted.insert(SiteId::new(&ladders, &at(1), &Rung::Base));
    audit.solo = true;
    audit.measure(Some(&previous), &rejected, &mut blame::Round::default(), &ladders, &table);
    assert_eq!(audit.elements[0].state, "refuted");
    assert_eq!(audit.elements[0].harmed, BTreeSet::from([FIRST]));
    audit.control_inputs(&tracks, &[]);
    assert_eq!(request(&mut audit, &alias, 4), 0);
    assert!(!audit.adoptable(0));
    assert!(audit.pending.is_empty());
    assert_eq!(audit.elements[0].requesters.len(), 4);
}

#[test]
fn wp541_spent_alias_reopens_at_its_original_requester_only_once() {
    let (tracks, mut file) = retry_inputs();
    let rule = slip_model::migrate::MigrateRule::parse("legacy", "acme").unwrap();
    let at = site(b"/src/n.cpp", 42, 43);
    let failures = BTreeMap::from([(at.clone(), "diagnostic")]);
    for (changed, exhausted) in [(false, false), (true, false), (false, true), (true, true)] {
        file.path = b"/other".to_vec();
        let (mut p, table, moving) = physical_tests::aliases::alias_fixture();
        let step = |p: &mut Projection, round| {
            p.step(
                &failures,
                round,
                false,
                &BTreeSet::from([moving]),
                Some(Context { table: &table, rule: &rule }),
            );
        };
        p.trace.ledger.audit.control_inputs(&tracks, &[]);
        step(&mut p, 1);
        assert_eq!(p.trace.ledger.audit.elements[0].kind, "old_spelling_alias");
        let reject = |p: &mut Projection, round| {
            let audit = &mut p.trace.ledger.audit;
            assert_eq!(audit.pending, [0]);
            audit.pending.clear();
            let e = &mut audit.elements[0];
            e.state = "refuted";
            e.harmed.insert(FIRST);
            e.requesters.values_mut().next().unwrap().spent = Some(round);
            let slot = e.change.clone().unwrap();
            p.ladders.undo(&slot);
            p.trials.park(&BTreeSet::from([slot]), &mut p.pins);
            p.trace.cursor.bases.insert(at.clone(), A);
            p.trace.cursor.spend(&at, "old_spelling_alias");
            if exhausted {
                p.trials.advance_past(&at, "hard_pin");
            }
        };
        reject(&mut p, 1);
        if changed {
            file.path = b"/input".to_vec();
        }
        p.trace.ledger.audit.control_inputs(&tracks, std::slice::from_ref(&file));
        step(&mut p, 2);
        if changed {
            assert_eq!(p.trials.alias_slots().len(), 1);
            let e = &p.trace.ledger.audit.elements[0];
            assert_eq!(e.reapplied, 1);
            assert!(e.requesters.values().all(|r| r.spent.is_none()));
            reject(&mut p, 2);
            p.trace.ledger.audit.control_inputs(&tracks, &[]);
            step(&mut p, 3);
        }
        assert!(p.trials.alias_slots().is_empty());
        if exhausted {
            assert!(p.pins.is_empty());
            assert!(p.trials.exhausted.contains(&at));
        }
        assert_eq!(p.trace.ledger.audit.elements[0].state, "refuted");
        assert_eq!(
            p.trace.ledger.audit.elements.iter().filter(|e| e.kind == "old_spelling_alias").count(),
            1
        );
    }
}

#[test]
fn wp541_waiting_import_remembers_the_control_that_judged_it() {
    let (p, table, _) = physical_tests::aliases::queued_alias();
    let slot = p.trace.ledger.audit.elements[0].change.clone().unwrap();
    let audit = &mut Audit::default();
    let (tracks, mut file) = retry_inputs();
    file.path = b"/input".to_vec();
    let ask = |audit: &mut Audit, round| {
        audit.propose_write(
            round,
            &Source::Site(at(round)),
            "old_spelling_alias",
            &BTreeSet::new(),
            &BTreeSet::new(),
            &Value::Null,
            &table,
            &p.ladders,
            Some(&slot),
            None,
            BTreeSet::new(),
        )
    };
    // Another subset advances the original control while this singleton waits.
    audit.control_inputs(&tracks, &[]);
    assert_eq!(ask(audit, 1), 0);
    audit.control_inputs(&tracks, std::slice::from_ref(&file));
    let mut previous = image(2, &[]);
    previous.accepted.insert(FIRST);
    let mut current = image(3, &[]);
    current.rejected.insert(FIRST);
    current.refuted.insert(SiteId::new(&p.ladders, &at(1), &Rung::Base));
    audit.solo = true;
    audit.measure(Some(&previous), &current, &mut blame::Round::default(), &p.ladders, &table);
    assert_eq!(audit.elements[0].state, "refuted");
    assert_eq!(audit.elements[0].harmed, BTreeSet::from([FIRST]));
    assert!(!audit.kept_writes(), "the failed singleton cannot supply a new control");
    assert_eq!(ask(audit, 4), 0);
    assert!(audit.pending.is_empty());
    // Removing a changed file from the overlay restores its original bytes.
    audit.control_inputs(&tracks, &[]);
    assert_eq!(ask(audit, 5), 0);
    assert_eq!(audit.pending, [0]);
}

#[test]
fn wp541_steps_same_site_different_writes_and_kinds_have_separate_verdicts() {
    let mut audit = Audit::default();
    let table = Physical::default();
    for (round, text, kind, expected) in [
        (1, "first", "spelling_step", 0),
        (2, "other", "spelling_step", 1),
        (3, "first", "directive_retarget", 2),
        (4, "first", "spelling_step", 0),
    ] {
        let mut proposals = Proposals::default();
        proposals.add(Proposal {
            site: at(1),
            rungs: vec![(round as u32, Rung::replace(vec![Piece::Literal(text.into())]))],
            subjects: vec![],
            unit: vec![],
        });
        let ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
        let id = audit.propose_write(
            round,
            &Source::Site(at(1)),
            kind,
            &BTreeSet::new(),
            &BTreeSet::new(),
            &Value::Null,
            &table,
            &ladders,
            (kind != "spelling_step").then_some(&at(1)),
            None,
            BTreeSet::new(),
        );
        assert_eq!(id, expected);
        if round < 4 {
            assert_eq!(audit.pending.pop(), Some(id));
            audit.elements[id].state = "refuted";
        } else {
            assert!(audit.pending.is_empty());
            assert!(!audit.adoptable(id));
        }
    }
}

#[test]
fn wp541_intersecting_pin_sets_have_independent_verdicts() {
    let (table, ladders) = fixture();
    let mut audit = Audit::default();
    let request = |a: &mut Audit, kind, keys| {
        a.propose(
            1,
            &Source::Site(at(1)),
            kind,
            &BTreeSet::from([A]),
            &keys,
            &Value::Null,
            &table,
            &ladders,
        )
    };
    let id = request(&mut audit, "hard_pin", BTreeSet::from([A, PEER]));
    audit.pending.clear();
    audit.elements[id].state = "reverted";
    assert_eq!(request(&mut audit, "co_location", BTreeSet::from([A, PEER])), id);
    let other = request(&mut audit, "co_location", BTreeSet::from([A, B, PEER]));
    assert_ne!(id, other);
    assert_eq!(audit.pending, [other]);
    assert!(!audit.adoptable(id));
    assert!(audit.adoptable(other));
}
