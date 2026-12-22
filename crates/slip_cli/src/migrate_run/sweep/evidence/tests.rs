//! WP-510. Drive the controller through its ordinary proposal, comparison
//! and decision entry points, with a fresh baseline for each judged map.
use super::*;

const A: Digest = Digest([1; 32]);
const B: Digest = Digest([2; 32]);
const PEER: Digest = Digest([3; 32]);
const HELD: Digest = Digest([4; 32]);
const FIRST: Digest = Digest([5; 32]);
const SECOND: Digest = Digest([6; 32]);
const THIRD: Digest = Digest([7; 32]);

fn at(offset: u64) -> Site {
    site(b"/source", offset, offset + 1)
}

fn neighbour() -> Site {
    site(b"/reader", 1, 2)
}

fn fixture() -> (Physical, Ladders) {
    let mut table = Physical::default();
    table.tie(A, PEER);
    let mut proposals = Proposals::default();
    for (place, subject) in [(at(1), A), (at(2), B), (at(3), HELD), (neighbour(), PEER)] {
        proposals.observe(place, &[subject], Reason::None);
    }
    proposals.observe(site(b"/reader", 7, 8), &[PEER, B], Reason::None);
    (table, proposals.reduce(|_, _| Base { rank: u32::MAX, start: false }))
}

fn image(round: u64, pins: &[Digest]) -> Baseline {
    Baseline {
        pins: pins.iter().copied().collect(),
        chosen: BTreeMap::new(),
        accepted: BTreeSet::new(),
        rejected: BTreeSet::new(),
        base_readers: BTreeSet::new(),
        confirmed: BTreeSet::new(),
        refuted: BTreeSet::new(),
        overlay: Digest([0; 32]),
        verify_round: round,
        score: (0, 0, pins.len(), round),
    }
}

fn propose(
    audit: &mut Audit,
    table: &Physical,
    ladders: &Ladders,
    round: u64,
    origin: Site,
    key: Digest,
) -> usize {
    audit.propose(
        round,
        &Source::Site(origin),
        "hard_pin",
        &BTreeSet::from([key]),
        &table.close([key]),
        &Value::Null,
        table,
        ladders,
    )
}

#[test]
fn wp510_useless_pin_releases_its_closure_and_reports_the_unrepaired_origin() {
    let (table, ladders) = fixture();
    let mut audit = Audit::default();
    let mut decisions = Decisions::default();
    let before = image(1, &[HELD]);
    let mut after = image(2, &[HELD, A, PEER]);
    let id = propose(&mut audit, &table, &ladders, 1, at(1), A);
    let mut blame = blame::Round::default();
    blame.binding(at(1), false);
    after.refuted.insert(SiteId::new(&ladders, &at(1), &Rung::Base));
    audit.measure(Some(&before), &after, &mut blame, &ladders, &table);
    let pins = audit.decide(&mut decisions, &after.pins, &blame, &ladders).unwrap();
    assert_eq!(pins, before.pins);
    assert_eq!(decisions.removed, 2);
    assert_eq!(audit.elements[id].state, "reverted");
    assert_eq!(audit.unrepaired(), Value::Array(vec![blame::location(&at(1))]));
    assert_eq!(audit.next_batch(&mut decisions, &pins), None);
    let mut trials = Trials::default();
    Audit::restore_decisions(&decisions, &ladders, &mut trials, &mut BTreeSet::new());
    assert_eq!(trials.exhausted, BTreeSet::from([at(1)]));
}

// The same binding vote can persist after a pin. Its new participant
// sides belong to the new choice, even at the same base spelling. The
// judge still rejects it and the exhausted hard pin cannot run again.
#[test]
fn wp510_a_repeated_binding_after_a_context_change_remains_rejected() {
    let (table, ladders) = fixture();
    let mut p = Projection { ladders, ..Projection::default() };
    let observe = |p: &mut Projection, round, pins: &[Digest], live: &[Digest]| {
        let mut blame = blame::Round::default();
        blame.binding(at(1), false);
        p.observe_judgment(
            round,
            &table,
            pins,
            &live.iter().copied().collect(),
            &publication_tests::checked(),
            &publication::Verdict {
                verify_round: round,
                checked: true,
                ..publication::Verdict::default()
            },
            &BTreeSet::new(),
            &mut blame,
            FIRST,
        );
        blame
    };
    let before = observe(&mut p, 1, &[HELD], &[A, PEER, B]);
    let id = propose(&mut p.trace.ledger.audit, &table, &p.ladders, 1, at(1), A);
    let pins = BTreeSet::from([HELD, A, PEER]);
    let after = observe(&mut p, 2, &[HELD, A, PEER], &[B]);
    let initial = before.sites[&at(1)].choice.as_ref().unwrap();
    let current = after.sites[&at(1)].choice.as_ref().unwrap();
    assert_eq!(initial.site, current.site);
    assert_eq!(initial.write, current.write);
    assert_ne!(initial.ctx, current.ctx);
    assert_eq!(before.failures, after.failures);
    assert!(!after.can_accept());
    let audit = &mut p.trace.ledger.audit;
    let mut decisions = Decisions::default();
    assert_eq!(audit.decide(&mut decisions, &pins, &after, &p.ladders), None);
    assert_eq!(audit.elements[id].state, "accepted");
    assert_eq!(decisions.removed, 0);
    let mut trials = Trials::default();
    Audit::restore_decisions(&decisions, &p.ladders, &mut trials, &mut BTreeSet::new());
    assert!(trials.exhausted.contains(&at(1)));
    assert_eq!(audit.next_batch(&mut decisions, &pins), None);
}

#[test]
fn wp510_a_direct_vote_must_match_the_evidence_round_choice() {
    let (table, ladders) = fixture();
    let live = BTreeSet::from([A, PEER, B]);
    let choice =
        ledger::Identities::new(&ladders, &table, &live).choice(&ladders, &at(1), &Rung::Base);
    let mut changed_write = choice.clone();
    changed_write.write = ledger::WriteId::Write(FIRST);
    let mut changed_unit = choice.clone();
    changed_unit.unit = Some(SECOND);
    for (before, after, revert) in [
        (Some(&choice), Some(&choice), true),
        (Some(&choice), Some(&changed_write), false),
        (Some(&choice), Some(&changed_unit), false),
        (Some(&choice), None, false),
        (None, Some(&choice), false),
    ] {
        let mut audit = Audit::default();
        let mut decisions = Decisions::default();
        let old = image(1, &[]);
        let new = image(3, &[A, PEER]);
        let vote = |identity: Option<&ledger::Choice>| {
            let mut blame = blame::Round::default();
            blame.binding(at(1), false);
            blame.sites.get_mut(&at(1)).unwrap().choice = identity.cloned();
            blame
        };
        audit.measure(None, &old, &mut vote(before), &ladders, &table);
        // Round two saw another choice. The replay refers back to one.
        audit.measure(None, &image(2, &[]), &mut vote(Some(&changed_unit)), &ladders, &table);
        audit.replay = Some(1);
        let id = propose(&mut audit, &table, &ladders, 2, at(1), A);
        let mut blame = vote(after);
        audit.measure(Some(&old), &new, &mut blame, &ladders, &table);
        let replacement = audit.decide(&mut decisions, &new.pins, &blame, &ladders);
        assert_eq!(replacement, revert.then(BTreeSet::new));
        assert_eq!(audit.elements[id].state, if revert { "reverted" } else { "accepted" });
    }
}

#[test]
fn wp510_only_a_vote_or_root_disproves_the_pin_at_its_origin() {
    let (table, ladders) = fixture();
    for first in [Some(true), Some(false), None] {
        let mut audit = Audit::default();
        let mut decisions = Decisions::default();
        let before = image(1, &[]);
        let mut after = image(2, &[B]);
        propose(&mut audit, &table, &ladders, 1, at(2), B);
        let mut blame = blame::Round::default();
        if first.is_some() {
            blame.failures.insert(at(2), "diagnostic");
            blame.sites.entry(at(2)).or_default().first = first;
        } else {
            // A failed insertion can flag its origin without a direct landing.
            blame.failures.insert(at(2), "repair");
        }
        after.refuted.insert(SiteId::new(&ladders, &at(2), &Rung::Base));
        audit.measure(Some(&before), &after, &mut blame, &ladders, &table);
        assert_eq!(
            audit.decide(&mut decisions, &after.pins, &blame, &ladders),
            (first == Some(true)).then(BTreeSet::new),
            "{first:?}"
        );
    }
}

#[test]
fn wp510_harm_follows_a_participant_across_files_and_ignores_a_same_file_bystander() {
    let (table, ladders) = fixture();
    let mut audit = Audit::default();
    let mut before = image(1, &[HELD]);
    before.accepted.extend([FIRST, SECOND]);
    let mut after = image(2, &[HELD, A, PEER, B]);
    after.rejected.extend([FIRST, SECOND]);
    let a = propose(&mut audit, &table, &ladders, 1, at(1), A);
    let b = propose(&mut audit, &table, &ladders, 1, at(2), B);
    let mut blame = blame::Round::default();
    blame.first.insert(FIRST, blame::Target::Unedited(neighbour()));
    blame.first.insert(SECOND, blame::Target::Unedited(at(3)));
    audit.measure(Some(&before), &after, &mut blame, &ladders, &table);
    assert_eq!(audit.elements[a].harmed, BTreeSet::from([FIRST]));
    assert!(audit.elements[b].harmed.is_empty());
    assert_eq!(blame.newly_rejected.len(), 2);
    assert_eq!(
        blame.newly_rejected[0].get("elements"),
        Some(&Value::Array(vec![json_u64(a as u64)]))
    );
    assert_eq!(blame.newly_rejected[1].get("elements"), Some(&Value::Array(vec![])));
    // Exactly half is untraced. Defer A alone, without splitting the batch.
    let mut decisions = Decisions::default();
    assert_eq!(
        audit.decide(&mut decisions, &after.pins, &blame, &ladders),
        Some(BTreeSet::from([HELD, B]))
    );
    assert!(decisions.halves.is_empty());
}

#[test]
fn wp510_confirmed_neighbour_in_an_already_rejected_reader_inherits_the_cause() {
    let (table, ladders) = fixture();
    let mut audit = Audit::default();
    let mut before = image(1, &[]);
    before.rejected.insert(FIRST);
    let victim = site(b"/reader", 7, 8);
    let place = SiteId::new(&ladders, &victim, &Rung::Base);
    before.confirmed.insert(place.clone());
    let mut after = image(2, &[A, PEER]);
    after.rejected.insert(FIRST);
    after.refuted.insert(place);
    let cause = propose(&mut audit, &table, &ladders, 1, at(1), A);
    let mut blame = blame::Round::default();
    blame.binding(victim.clone(), false);
    blame.sites.get_mut(&victim).unwrap().readers.insert(FIRST);
    audit.measure(Some(&before), &after, &mut blame, &ladders, &table);
    assert!(blame.newly_rejected.is_empty() && audit.elements[cause].harmed.is_empty());
    let [trace] = blame.traced_sites.as_slice() else { panic!() };
    assert_eq!(trace.get("site"), Some(&blame::location(&victim)));
    assert_eq!(trace.get("elements"), Some(&Value::Array(vec![json_u64(cause as u64)])));
    let id = propose(&mut audit, &table, &ladders, 2, victim, B);
    let mut pin = json_obj(vec![]);
    audit.pin(id, B, &mut pin);
    assert_eq!(pin.get("cause"), Some(&json_u64(cause as u64)));
    assert_eq!(pin.get("generation"), Some(&json_u64(1)));
}

#[test]
fn wp510_split_trials_keep_the_other_half_queued_ahead_of_one_deferred_retry() {
    let (table, ladders) = fixture();
    let mut audit = Audit::default();
    let mut decisions = Decisions::default();
    let a = propose(&mut audit, &table, &ladders, 1, at(1), A);
    let b = propose(&mut audit, &table, &ladders, 1, at(2), B);
    let mut before = image(1, &[HELD]);
    before.accepted.extend([FIRST, SECOND, THIRD]);
    let mut after = image(2, &[HELD, A, PEER, B]);
    after.rejected.extend([FIRST, SECOND, THIRD]);
    let mut blame = blame::Round::default();
    blame.first.insert(FIRST, blame::Target::Unedited(neighbour()));
    audit.measure(Some(&before), &after, &mut blame, &ladders, &table);
    let released = audit.decide(&mut decisions, &after.pins, &blame, &ladders).unwrap();
    assert_eq!(released, before.pins);
    assert_eq!(decisions.removed, 3);
    // B has the smaller closure. Its first isolated trial costs one reader.
    let pins = audit.next_batch(&mut decisions, &released).unwrap();
    assert_eq!(pins, BTreeSet::from([HELD, B]));
    let mut isolated = image(3, &[HELD, B]);
    isolated.rejected.insert(FIRST);
    let harm = || {
        let mut blame = blame::Round::default();
        blame.first.insert(FIRST, blame::Target::Unedited(at(2)));
        blame
    };
    let mut blame = harm();
    audit.measure(Some(&before), &isolated, &mut blame, &ladders, &table);
    assert_eq!(audit.decide(&mut decisions, &pins, &blame, &ladders), Some(released.clone()));
    assert_eq!(audit.elements[b].state, "deferred");
    // The other half goes first. A's untraced-batch cost must be gone.
    let pins = audit.next_batch(&mut decisions, &released).unwrap();
    assert_eq!(pins, BTreeSet::from([HELD, A, PEER]));
    assert!(audit.elements[a].harmed.is_empty());
    let mut other = image(4, &[HELD, A, PEER]);
    other.accepted.insert(FIRST);
    let mut blame = blame::Round::default();
    audit.measure(Some(&before), &other, &mut blame, &ladders, &table);
    assert_eq!(audit.decide(&mut decisions, &pins, &blame, &ladders), None);
    let retry = audit.next_batch(&mut decisions, &pins).unwrap();
    assert_eq!(retry, after.pins);
    let mut blame = harm();
    after.verify_round = 5;
    after.rejected = BTreeSet::from([FIRST]);
    audit.measure(Some(&other), &after, &mut blame, &ladders, &table);
    assert_eq!(audit.decide(&mut decisions, &retry, &blame, &ladders), None);
    assert_eq!(audit.elements[b].state, "accepted");
    assert_eq!(audit.elements[b].reapplied, 2);
    assert_eq!(audit.next_batch(&mut decisions, &retry), None);
    assert!(audit.pending.is_empty() && audit.measured.is_empty());
}

#[test]
fn wp510_reverted_keys_disappear_from_active_pins_before_the_replacement_map() {
    let (table, ladders) = fixture();
    let mut p = Projection { ladders, ..Projection::default() };
    let before = image(1, &[]);
    let mut after = image(2, &[A, PEER, B]);
    after.refuted.insert(SiteId::new(&p.ladders, &at(1), &Rung::Base));
    let audit = &mut p.trace.ledger.audit;
    let removed = propose(audit, &table, &p.ladders, 1, at(1), A);
    let kept = propose(audit, &table, &p.ladders, 1, at(2), B);
    for (id, key) in [(removed, A), (removed, PEER), (kept, B)] {
        let mut row = json_obj(vec![("key", Value::Str(key.to_string()))]);
        audit.pin(id, key, &mut row);
        p.evidence.push(row);
    }
    let mut blame = blame::Round::default();
    blame.binding(at(1), false);
    audit.measure(Some(&before), &after, &mut blame, &p.ladders, &table);
    p.trace.replacement = audit.decide(&mut p.trace.decisions, &after.pins, &blame, &p.ladders);
    assert_eq!(p.trace.replacement, Some(BTreeSet::from([B])));
    p.trace.ledger.previous = Some(after);
    let active = Value::Array(vec![p.evidence[2].clone()]);
    assert_eq!(p.active_evidence(), active);
    p.trace.replacement = None;
    p.trace.ledger.previous = Some(image(3, &[B]));
    assert_eq!(p.active_evidence(), active);
}

#[test]
fn wp510_reversion_keeps_an_identity_still_required_by_an_accepted_element() {
    let (table, ladders) = fixture();
    let mut audit = Audit::default();
    let mut decisions = Decisions::default();
    let before = image(1, &[]);
    let mut after = image(2, &[A, PEER]);
    let removed = propose(&mut audit, &table, &ladders, 1, at(1), A);
    let kept = propose(&mut audit, &table, &ladders, 1, neighbour(), PEER);
    let mut blame = blame::Round::default();
    blame.binding(at(1), false);
    after.refuted.insert(SiteId::new(&ladders, &at(1), &Rung::Base));
    audit.measure(Some(&before), &after, &mut blame, &ladders, &table);
    assert_eq!(audit.decide(&mut decisions, &after.pins, &blame, &ladders), None);
    assert_eq!(decisions.removed, 0);
    assert_eq!(audit.elements[removed].state, "reverted");
    assert_eq!(audit.elements[kept].state, "accepted");
}

#[test]
fn wp510_only_the_newly_adopted_family_can_charge_a_trial() {
    let (table, ladders) = fixture();
    let victim = neighbour();
    let place = SiteId::new(&ladders, &victim, &Rung::Base);
    for already_stayed in [false, true] {
        let mut audit = Audit::default();
        let mut before = image(1, if already_stayed { &[A, PEER] } else { &[] });
        before.accepted.insert(FIRST);
        before.confirmed.insert(place.clone());
        let mut after = image(2, &[A, PEER, B]);
        after.rejected.insert(FIRST);
        after.refuted.insert(place.clone());
        let a = propose(&mut audit, &table, &ladders, 1, at(1), A);
        let b = propose(&mut audit, &table, &ladders, 1, at(2), B);
        let mut blame = blame::Round::default();
        blame.binding(victim.clone(), false);
        blame.first.insert(FIRST, blame::Target::Unedited(victim.clone()));
        audit.measure(Some(&before), &after, &mut blame, &ladders, &table);
        assert_eq!(audit.elements[a].harmed.contains(&FIRST), !already_stayed);
        assert!(audit.elements[b].harmed.is_empty());
        let links = if already_stayed { vec![] } else { vec![json_u64(a as u64)] };
        for rows in [&blame.traced_sites, &blame.newly_rejected] {
            let [row] = rows.as_slice() else { panic!("expected one observation") };
            assert_eq!(row.get("elements"), Some(&Value::Array(links.clone())));
        }
    }
}

#[test]
fn wp509_only_the_newly_pinned_participant_harms_the_reader() {
    let [staying, moved, reader] = [1, 2, 3].map(|n| Digest([n; 32]));
    let at = site(b"/call.cpp", 10, 14);
    let mut proposals = Proposals::default();
    proposals.observe(at.clone(), &[staying, moved], Reason::None);
    let ladders = proposals.reduce(|_, _| Base { rank: 0, start: false });
    let table = Physical::default();
    let mut audit = Audit::default();
    for key in [staying, moved] {
        let keys = BTreeSet::from([key]);
        audit.propose(
            1,
            &Source::Unit(key),
            "hard_pin",
            &keys,
            &keys,
            &Value::Null,
            &table,
            &ladders,
        );
    }
    let previous = Baseline {
        pins: BTreeSet::from([staying]),
        chosen: BTreeMap::new(),
        rejected: BTreeSet::new(),
        accepted: BTreeSet::from([reader]),
        base_readers: BTreeSet::new(),
        confirmed: BTreeSet::new(),
        refuted: BTreeSet::new(),
        overlay: Digest([4; 32]),
        verify_round: 1,
        score: (0, 0, 1, 1),
    };
    let current = Baseline {
        pins: BTreeSet::from([staying, moved]),
        accepted: BTreeSet::new(),
        rejected: BTreeSet::from([reader]),
        overlay: Digest([5; 32]),
        verify_round: 2,
        score: (1, 1, 2, 2),
        ..previous.clone()
    };
    let mut blame = blame::Round::default();
    blame.first.insert(reader, blame::Target::Unedited(at));
    audit.measure(Some(&previous), &current, &mut blame, &ladders, &table);
    let [new] = blame.newly_rejected.as_slice() else { panic!() };
    assert_eq!(new.get("reader"), Some(&Value::Str(reader.to_string())));
    assert_eq!(new.get("elements"), Some(&Value::Array(vec![json_u64(1)])));
    let all = audit.json();
    for elements in [all.as_array().unwrap(), blame.elements.as_slice()] {
        let [old, new] = elements else { panic!() };
        assert_eq!(old.get("harmed"), Some(&json_u64(0)));
        assert_eq!(old.get("harmed_readers"), Some(&Value::Array(vec![])));
        assert_eq!(new.get("harmed"), Some(&json_u64(1)));
        assert_eq!(new.get("harmed_readers"), Some(&keys(&BTreeSet::from([reader]))));
    }
}
