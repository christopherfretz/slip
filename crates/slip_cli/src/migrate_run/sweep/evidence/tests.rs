//! WP-510. Drive the controller through its ordinary proposal, comparison
//! and decision entry points, with a fresh baseline for each judged map.
use super::*;
use crate::migrate_run::UnitTrack;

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

pub(super) fn image(round: u64, pins: &[Digest]) -> Baseline {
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
    // Even one uncharged reader prevents acceptance.
    assert_eq!(blame.uncharged, BTreeSet::from([SECOND]));
    assert_eq!(audit.elements[b].state, "unattributed");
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
fn wp510_linked_trial_is_deferred_once_before_a_retry() {
    let (table, ladders) = fixture();
    let mut audit = Audit::default();
    let mut decisions = Decisions::default();
    let mut before = image(1, &[HELD]);
    before.accepted.extend([FIRST, SECOND, THIRD]);
    let b = propose(&mut audit, &table, &ladders, 1, at(2), B);
    let released = before.pins.clone();
    let pins = BTreeSet::from([HELD, B]);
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
    // Independent work can still precede a deferred retry.
    let a = propose(&mut audit, &table, &ladders, 3, at(1), A);
    let pins = BTreeSet::from([HELD, A, PEER]);
    assert_eq!(pins, BTreeSet::from([HELD, A, PEER]));
    assert!(audit.elements[a].harmed.is_empty());
    let mut other = image(4, &[HELD, A, PEER]);
    other.accepted.insert(FIRST);
    let mut blame = blame::Round::default();
    audit.measure(Some(&before), &other, &mut blame, &ladders, &table);
    assert_eq!(audit.decide(&mut decisions, &pins, &blame, &ladders), None);
    let retry = audit.next_batch(&mut decisions, &pins).unwrap();
    let mut after = image(5, &[HELD, A, PEER, B]);
    assert_eq!(retry, after.pins);
    let mut blame = harm();
    after.rejected = BTreeSet::from([FIRST]);
    audit.measure(Some(&other), &after, &mut blame, &ladders, &table);
    assert_eq!(audit.decide(&mut decisions, &retry, &blame, &ladders), None);
    assert_eq!(audit.elements[b].state, "accepted");
    assert_eq!(audit.elements[b].reapplied, 1);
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
    let mut after = image(2, &[A, PEER, B]);
    let removed = propose(&mut audit, &table, &ladders, 1, at(1), A);
    // Use overlapping but distinct sets. Equal sets now have one verdict.
    let kept = audit.propose(
        1,
        &Source::Site(neighbour()),
        "hard_pin",
        &BTreeSet::from([PEER, B]),
        &table.close([PEER, B]),
        &Value::Null,
        &table,
        &ladders,
    );
    assert_ne!(removed, kept);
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
fn wp517_findings_charge_new_or_released_keys_once_and_only_in_their_reader() {
    let (table, ladders) = fixture();
    for releasing in [false, true] {
        let mut audit = Audit::default();
        let a = propose(&mut audit, &table, &ladders, 1, at(1), A);
        let b = propose(&mut audit, &table, &ladders, 1, at(2), B);
        let held = propose(&mut audit, &table, &ladders, 1, at(3), HELD);
        let mut before = image(1, &[HELD]);
        let mut after = image(2, &[HELD, B]);
        if releasing {
            before.pins.extend([A, PEER]);
        } else {
            after.pins.extend([A, PEER]);
        }
        before.accepted.extend([FIRST, SECOND]);
        before.rejected.insert(THIRD);
        after.rejected.extend([FIRST, SECOND, THIRD]);
        let mut blame = blame::Round::default();
        blame.finding_keys.insert(FIRST, BTreeSet::from([A, PEER, HELD]));
        blame.finding_keys.insert(SECOND, BTreeSet::from([B]));
        blame.finding_keys.insert(THIRD, BTreeSet::from([A, B]));
        blame.first.insert(FIRST, blame::Target::Unedited(at(3)));
        blame.first.insert(SECOND, blame::Target::Unit(B));
        audit.measure(Some(&before), &after, &mut blame, &ladders, &table);
        assert_eq!(audit.elements[a].harmed, BTreeSet::from([FIRST]));
        assert_eq!(audit.elements[b].harmed, BTreeSet::from([SECOND]));
        assert!(audit.elements[held].harmed.is_empty());
        assert_eq!(blame.newly_rejected.len(), 2);
        for (row, id) in blame.newly_rejected.iter().zip([a, b]) {
            assert_eq!(row.get("elements"), Some(&Value::Array(vec![json_u64(id as u64)])));
        }
        assert_eq!(audit.causes.len(), 1);
        assert_eq!(audit.causes.get(&Origin::Unit(B)), Some(&b));
    }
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
fn wp517_split_rejects_linked_excess_harm_without_a_solo_retry() {
    let (table, ladders) = fixture();
    for reverse in [false, true] {
        let mut audit = Audit::default();
        let mut inputs = [(at(1), A), (at(2), B)];
        if reverse {
            inputs.reverse();
        }
        let [mut a, mut b] =
            inputs.map(|(origin, key)| propose(&mut audit, &table, &ladders, 1, origin, key));
        if reverse {
            std::mem::swap(&mut a, &mut b);
        }
        let mut before = image(1, &[HELD]);
        let mut after = image(2, &[HELD, A, PEER, B]);
        before.accepted.extend([FIRST, SECOND, THIRD]);
        after.rejected.extend([FIRST, SECOND, THIRD]);
        let mut blame = blame::Round::default();
        blame.finding_keys.insert(FIRST, BTreeSet::from([PEER]));
        audit.measure(Some(&before), &after, &mut blame, &ladders, &table);
        let mut p = Projection { ladders: ladders.clone(), ..Projection::default() };
        p.trace.ledger.audit = audit;
        p.last_round = 2;
        let cx = Context {
            table: &table,
            rule: &slip_model::migrate::MigrateRule::parse("legacy", "acme").unwrap(),
        };
        assert!(p.isolate(&mut blame, &after.pins, cx, &BTreeSet::new(), &[], true));
        assert_eq!(p.trace.replacement, Some(before.pins));
        let audit = &p.trace.ledger.audit;
        assert_eq!(audit.elements[a].state, "reverted");
        assert_eq!(audit.elements[b].state, "unattributed");
        assert_eq!(audit.spent(), json_u64(1));
        assert_eq!(audit.elements[a].reapplied, 0);
        assert!(!audit.elements[a].deferred);
    }
}

#[test]
fn wp523_equal_linked_help_cannot_override_an_uncharged_reader() {
    let (table, ladders) = fixture();
    let mut audit = Audit::default();
    let a = propose(&mut audit, &table, &ladders, 1, at(1), A);
    let b = propose(&mut audit, &table, &ladders, 1, at(2), B);
    audit.elements[a].signals.helped.insert(Digest([8; 32]));
    let mut before = image(1, &[HELD]);
    let mut after = image(2, &[HELD, A, PEER, B]);
    before.accepted.extend([FIRST, SECOND, THIRD]);
    after.rejected.extend([FIRST, SECOND, THIRD]);
    let mut blame = blame::Round::default();
    blame.first.insert(FIRST, blame::Target::Unedited(neighbour()));
    audit.measure(Some(&before), &after, &mut blame, &ladders, &table);
    let mut p = Projection { ladders, ..Projection::default() };
    p.trace.ledger.audit = audit;
    p.last_round = 2;
    let cx = Context {
        table: &table,
        rule: &slip_model::migrate::MigrateRule::parse("legacy", "acme").unwrap(),
    };
    assert!(p.isolate(&mut blame, &after.pins, cx, &BTreeSet::new(), &[], true));
    assert_eq!(p.trace.replacement, Some(before.pins));
    for id in [a, b] {
        assert_eq!(p.trace.ledger.audit.elements[id].state, "unattributed");
    }
}

mod wp522;

fn retarget_diagnostic(
    ladders: &mut Ladders,
) -> (Site, Overlay, crate::verify_diagnostics::Evidence) {
    use crate::verify_diagnostics::{Diagnostic, Evidence, Kind, Site as Point, UnitEvidence};
    use slip_model::hash::content_digest;
    use slip_model::overlay::OverlaySpan;
    use slip_reduce::ladder::{Piece, Proposal};

    let path = b"/directive.h";
    let slot = site(path, 16, 22);
    let Site::Range(range) = &slot else { unreachable!() };
    let mut proposal = Proposals::default();
    proposal.add(Proposal {
        site: slot.clone(),
        rungs: vec![(1, Rung::replace(vec![Piece::Literal(b"::acme".to_vec())]))],
        subjects: vec![HELD],
        unit: vec![],
    });
    ladders.sites.extend(proposal.reduce(|_, _| Base { rank: u32::MAX, start: false }).sites);
    ladders.nominations.insert(range.clone(), THIRD);
    let content =
        |bytes: &[u8]| Content { size: bytes.len() as u64, content: content_digest(bytes) };
    let post = content(b"using namespace ::acme;");
    let overlay = Overlay {
        edits: HELD,
        files: vec![OverlayFile {
            path: path.to_vec(),
            pre: content(b"using namespace legacy;"),
            post,
            spans: vec![OverlaySpan { pre_lo: 16, pre_hi: 22, post_lo: 16, post_hi: 22 }],
        }],
        spellings: vec![],
        spelling_roles: vec![],
        heads: vec![],
        residue: vec![],
    };
    overlay.validate().unwrap();
    let caret = Point {
        file: slip_model::FileRef { path: path.to_vec(), size: post.size, content: post.content },
        lo: 18,
        hi: 18,
        kind: Kind::Caret,
    };
    let mut evidence = Evidence::new();
    evidence.diagnosed.insert(
        THIRD,
        UnitEvidence {
            diagnostics: vec![Diagnostic { message: "bad nomination".into(), sites: vec![caret] }],
            ..Default::default()
        },
    );
    (slot, overlay, evidence)
}

#[test]
fn wp517_first_diagnostic_on_the_directive_charges_it_without_a_route() {
    let (table, mut ladders) = fixture();
    let (slot, overlay, evidence) = retarget_diagnostic(&mut ladders);
    // Two unrelated, unlinked failures force the pin batch to split.
    let readers = [FIRST, SECOND, THIRD];
    let mut checked = publication_tests::checked();
    checked.parsed_readers.clear();
    checked.observers = readers
        .into_iter()
        .map(|observer| slip_verify::run::migration::MigrationVerdict {
            observer,
            ..checked.observers[0].clone()
        })
        .collect();
    let verdict = publication::Verdict {
        checked: true,
        verify_round: 2,
        rejected: readers.into_iter().map(|id| (id, publication::Rejection::default())).collect(),
        ..Default::default()
    };
    let mut p = Projection { ladders, ..Default::default() };
    let mut before = image(1, &[HELD]);
    before.accepted.extend(readers);
    p.trace.ledger.previous = Some(before);
    let audit = &mut p.trace.ledger.audit;
    let a = propose(audit, &table, &p.ladders, 1, at(1), A);
    let b = propose(audit, &table, &p.ladders, 1, at(2), B);
    audit.nomination(1, &slot, &slot, "directive_retarget", &table, &p.ladders);
    let id = audit.directives[&slot];
    let mut blame = blame::Round::default();
    let live = BTreeSet::new();
    blame.attribute(
        &p.survey,
        &overlay,
        &p.ladders,
        &live,
        &verdict,
        &publication_tests::report(),
        &evidence,
    );
    assert_eq!(blame.first[&THIRD], blame::Target::Edited(slot.clone()));
    assert!(blame.routes.is_empty());
    audit.charge_directives(&p.ladders, &mut blame);
    p.observe_judgment(
        1,
        &table,
        &[HELD, A, PEER, B],
        &live,
        &checked,
        &verdict,
        &live,
        &mut blame,
        HELD,
    );
    let audit = &mut p.trace.ledger.audit;
    let element = audit.elements[id].json(audit.provisional(id));
    assert_eq!(element.get("harmed_readers"), Some(&keys(&[THIRD].into())));
    assert_eq!(element.get("helped"), Some(&json_u64(0)));
    let rejected = blame
        .newly_rejected
        .iter()
        .find(|r| r.get("reader") == Some(&Value::Str(THIRD.to_string())))
        .unwrap();
    assert_eq!(rejected.get("elements"), Some(&Value::Array(vec![json_u64(id as u64)])));
    // A direct failure spends the directive before the pin-only split.
    assert_eq!(audit.spent(), json_u64(1));
    assert_eq!(audit.elements[id].state, "reverted");
    assert_eq!(p.ladders.sites[&slot].number(), 1);
    let rule = slip_model::migrate::MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    p.last_round = 2;
    p.trace.decisions.pass = 2;
    assert!(p.isolate(&mut blame, &[HELD, A, PEER, B].into(), cx, &live, &[], true));
    assert_eq!(p.trace.replacement, Some([HELD].into()));
    let groups = &p.trace.decisions.schedule.waiting;
    assert_eq!(groups.iter().map(|g| g.ids.clone()).collect::<Vec<_>>(), [vec![b], vec![a]]);
    let audit = &p.trace.ledger.audit;
    // WP-534 carries this spent retarget into the nomination continuation.
    assert_eq!(audit.elements[id].state, "reverted");
    assert_eq!(audit.elements[id].reapplied, 0);
    // Isolation already removed the directly rejected write from the control.
    assert_eq!(p.ladders.sites[&slot].number(), 0);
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

#[test]
fn wp537_existing_pair_keeps_both_nomination_and_routed_request() {
    let (mut table, ladders) = fixture();
    let mut p = Projection { ladders, ..Projection::default() };
    let rule = slip_model::migrate::MigrateRule::parse("legacy", "acme").unwrap();
    let name = at(1);
    let request = neighbour();
    let path = b"/source".to_vec();
    let Site::Range(r) = &request else { unreachable!() };
    table
        .directive_routes
        .entry(r.clone())
        .or_default()
        .entry(SECOND)
        .or_default()
        .insert((path.clone(), 0));
    table
        .directives
        .entry(path.clone())
        .or_default()
        .entry((0, 4))
        .or_default()
        .insert((1, 2, A, false));
    p.survey.directives.entry((path, 0)).or_default().insert(rule.from.clone());
    let audit = &mut p.trace.ledger.audit;
    for (site, reader) in [(&name, FIRST), (&request, SECOND)] {
        let origin = Origin::of(&Source::Site(site.clone()), &p.ladders);
        audit.signals.entry((1, origin)).or_default().readers.insert(reader);
    }
    let split = blame::directives::Split { end: 4, key: A, path: rule.from.clone() };
    let slot = split.try_pair(&name, &mut p.ladders, &rule).unwrap();
    audit.nomination(1, &name, &slot, "directive_pair", &table, &p.ladders);
    p.paired.insert(slot.clone());
    let mut pending = BTreeSet::from([request]);
    let cx = Context { table: &table, rule: &rule };
    assert!(p.routed_pairs(&mut pending, 1, cx, &BTreeSet::from([PEER])));
    assert!(pending.is_empty());
    assert_eq!(p.paired, BTreeSet::from([slot]));
    let audit = &p.trace.ledger.audit;
    assert_eq!(audit.pending, [0]);
    let [pair] = &audit.elements[..] else { panic!() };
    assert_eq!(pair.requesters.len(), 2);
    assert_eq!(pair.signals.readers, BTreeSet::from([FIRST, SECOND]));
    assert!(audit.routed_report().contains("requesters=2"));
    assert!(audit.routed_report().contains("requested by /reader:1..2"));
}

#[test]
fn wp541_twenty_requests_share_one_decided_pin_even_after_replanning() {
    let (table, ladders) = fixture();
    let mut audit = Audit::default();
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
    let id = propose(&mut audit, &table, &ladders, 2, at(21), PEER);
    assert_eq!(id, 0);
    assert!(!audit.adoptable(id));
    assert_eq!(audit.elements[0].requesters.len(), 21);
    assert!(audit.pending.is_empty());
    assert_eq!(propose(&mut audit, &table, &ladders, 2, at(21), B), 1);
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
    let mut file = OverlayFile {
        path: b"/other".to_vec(),
        pre: Content { size: 1, content: A },
        post: Content { size: 1, content: B },
        spans: vec![],
    };
    audit.control_inputs(&tracks, &[]);
    assert_eq!(request(&mut audit, &alias, 1), 0);
    assert_eq!(request(&mut audit, &twin, 1), 1);
    assert_eq!(audit.pending, [0, 1]);
    audit.pending.clear();
    for state in ["reverted", "withdrawn", "refuted"] {
        audit.elements[0].state = state;
        audit.elements[0].harmed.insert(FIRST);
        audit.control_inputs(&tracks, &[file.clone()]);
        assert_eq!(request(&mut audit, &alias, 2), 0);
        assert!(!audit.adoptable(0));
        assert!(audit.pending.is_empty());
    }
    file.path = b"/input".to_vec();
    audit.control_inputs(&tracks, &[file]);
    assert_eq!(request(&mut audit, &alias, 3), 0);
    assert_eq!(audit.pending, [0]);
    assert!(audit.adoptable(0));
    audit.pending.clear();
    audit.elements[0].state = "refuted";
    audit.elements[0].harmed.insert(FIRST);
    audit.control_inputs(&tracks, &[]);
    assert_eq!(request(&mut audit, &alias, 4), 0);
    assert!(!audit.adoptable(0));
    assert!(audit.pending.is_empty());
    assert_eq!(audit.elements[0].requesters.len(), 4);
}
