//! Exercise map changes that cannot occur by editing files in a live run.
use super::*;
use slip_model::edits::{Side, TokenRange};
use slip_reduce::ladder::{Insertion, Proposal};
const KEY: Digest = Digest([42; 32]);
const READER: Digest = Digest([17; 32]);

fn write(text: &[u8]) -> Rung {
    Rung::replace(vec![Piece::Literal(text.to_vec())])
}

fn projection(at: &Site, rank: u32) -> Projection {
    let mut offers = Proposals::default();
    offers.add(Proposal {
        site: at.clone(),
        subjects: vec![KEY],
        rungs: vec![(rank, write(b"::acme")), (2, write(b"::other"))],
        unit: vec![],
    });
    Projection {
        ladders: offers.reduce(|_, _| Base { rank: 0, start: true }),
        ..Projection::default()
    }
}

fn accept(p: &mut Projection, table: &Physical) {
    let audit = &mut p.trace.ledger.audit;
    audit.measured = std::mem::take(&mut audit.pending);
    for &id in &audit.measured {
        audit.elements[id].state = "accepted";
    }
    p.retain_accepted(table, &BTreeSet::new());
}

fn nomination() -> (Projection, Physical, Site) {
    let at = site(b"/file", 16, 22);
    let Site::Range(r) = &at else { unreachable!() };
    let mut p = projection(&at, 1);
    assert!(p.ladders.advance(&at));
    p.ladders.nominations.insert(r.clone(), READER);
    p.guards.insert(at.clone(), (KEY, "legacy".into()));
    let mut table = Physical::default();
    table
        .directives
        .entry(r.path.clone())
        .or_default()
        .entry((0, 23))
        .or_default()
        .insert((16, 22, KEY, true));
    p.trace.ledger.audit.nomination(1, &at, &at, "directive_retarget", &table, &p.ladders);
    accept(&mut p, &table);
    (p, table, at)
}

fn carry(p: &mut Projection, table: &Physical) {
    p.carry_accepted(table, &BTreeSet::new(), &BTreeSet::new());
}

fn lost(p: &Projection, reason: &str) {
    let e = &p.trace.ledger.audit.elements[0];
    assert_eq!(e.state, "unavailable");
    assert_eq!(e.json().get("unavailable_reason"), Some(&Value::Str(reason.into())));
    assert_eq!(e.reapplied, 0);
}

#[test]
fn wp533_vanished_or_moved_anchors_cannot_write_stale_bytes() {
    for variant in 0..4 {
        let (mut p, mut table, at) = nomination();
        let rows = table.directives.values_mut().next().unwrap();
        let old = rows.pop_first().unwrap().1;
        match variant {
            0 => (),
            1 => {
                rows.insert((0, 24), old);
            }
            2 => {
                rows.insert((0, 23), BTreeSet::from([(16, 22, READER, true)]));
            }
            _ => {
                rows.insert((0, 23), BTreeSet::from([(17, 22, KEY, true)]));
            }
        }
        // Restore a stale frame, including the old offer. Even a selected
        // rung there is no reason to write at a vanished anchor.
        carry(&mut p, &table);
        lost(&p, "anchor_missing");
        assert!(!p.ladders.sites.contains_key(&at));
        assert!(p.ladders.nominations.is_empty() && p.guards.is_empty());
        assert!(p.trace.ledger.audit.directives.is_empty());
        let replacement = projection(&at, 1);
        p.ladders = replacement.ladders;
        p.trace.ledger.audit.nomination(3, &at, &at, "directive_retarget", &table, &p.ladders);
        assert_eq!(p.trace.ledger.audit.pending, [1]);
    }
}

#[test]
fn wp533_kind_is_part_of_an_accepted_identity() {
    let (mut p, table, at) = nomination();
    p.trace.ledger.audit.elements[0].kind = "directive_pair";
    carry(&mut p, &table);
    lost(&p, "identity_changed");
    assert!(!p.ladders.sites.contains_key(&at));
}

#[test]
fn wp533_refuted_and_withdrawn_owners_cannot_return_from_a_frame() {
    for state in ["refuted", "withdrawn", "reverted"] {
        let (mut p, table, at) = nomination();
        p.trace.ledger.audit.elements[0].state = state;
        carry(&mut p, &table);
        assert!(!p.ladders.sites.contains_key(&at));
        let e = &p.trace.ledger.audit.elements[0];
        assert_eq!(e.state, state);
        assert_eq!(e.reapplied, 0);
    }
}

#[test]
fn wp533_new_owner_and_terminal_reset_take_precedence() {
    let (mut p, table, at) = nomination();
    p.trace.ledger.audit.nomination(2, &at, &at, "directive_pair", &table, &p.ladders);
    assert!(p.ladders.advance(&at));
    carry(&mut p, &table);
    lost(&p, "owner_changed");
    assert_eq!(p.ladders.sites[&at].chosen(), &write(b"::other"));
    assert_eq!(p.trace.ledger.audit.directives[&at], 1);
    let (mut p, table, at) = nomination();
    p.trace.terminal_resets.insert(at.clone(), write(b"::acme"));
    carry(&mut p, &table);
    lost(&p, "terminal_reset");
    assert!(!p.ladders.sites.contains_key(&at));
}

#[test]
fn wp533_changed_participants_discard_the_guard_and_the_write() {
    let (mut p, table, at) = nomination();
    p.carry_accepted(&table, &BTreeSet::from([KEY]), &BTreeSet::new());
    lost(&p, "choice_changed");
    assert!(!p.guards.contains_key(&at));
    assert!(!p.ladders.sites.contains_key(&at));
}

#[test]
fn wp533_reordered_offers_use_the_judged_content_and_guard() {
    let (mut p, table, at) = nomination();
    let mut next = Projection::default();
    next.resume(p.trace);
    carry(&mut next, &table);
    assert_eq!(next.guards[&at], (KEY, "legacy".into()));
    assert_eq!(next.ladders.sites[&at].chosen(), &write(b"::acme"));
    assert_eq!(next.trace.ledger.audit.elements[0].reapplied, 1);

    p = projection(&at, 1);
    assert!(p.ladders.advance(&at));
    p.trace.ledger.audit.nomination(1, &at, &at, "site_write", &table, &p.ladders);
    accept(&mut p, &table);
    let mut fresh = projection(&at, 3);
    fresh.resume(p.trace);
    carry(&mut fresh, &table);
    assert_eq!(fresh.ladders.sites[&at].number(), 2);
    assert_eq!(fresh.ladders.sites[&at].chosen(), &write(b"::acme"));
    fresh.ladders.sites.clear();
    carry(&mut fresh, &table);
    assert_eq!(fresh.trace.ledger.audit.elements[0].unavailable, Some("site_missing"));
}

#[test]
fn wp533_a_retained_insertion_checks_the_whole_bound_token() {
    let (mut p, table, at) = nomination();
    p.trace.ledger.audit = Audit::default();
    p.ladders.undo(&at);
    let slot = Insertion { path: b"/file".to_vec(), at: 23, side: Side::After, rank: 2 };
    let insert = |l: &mut Ladders, lo| {
        assert!(
            l.insert_repair(&[(slot.clone(), TokenRange { lo, hi: 23 }, b"second".to_vec())], KEY)
        );
    };
    insert(&mut p.ladders, 22);
    let target = Site::Insert(slot.clone());
    p.trace.ledger.audit.nomination(1, &at, &target, "directive_pair", &table, &p.ladders);
    accept(&mut p, &table);
    let mut fresh = projection(&at, 1);
    fresh.resume(p.trace);
    carry(&mut fresh, &table);
    assert!(fresh.trace.ledger.audit.retained_pair(&at, &fresh.ladders));
    assert!(!fresh.paired.contains(&target));
    assert_eq!(fresh.ladders.sites[&target].chosen(), p.ladders.sites[&target].chosen());
    fresh.ladders = projection(&at, 1).ladders;
    insert(&mut fresh.ladders, 21);
    carry(&mut fresh, &table);
    assert_eq!(fresh.trace.ledger.audit.elements[0].unavailable, Some("slot_changed"));
    assert_eq!(fresh.ladders.sites[&target].number(), 1);
}

#[test]
fn wp533_keys_and_withdrawal_are_distinct_effects() {
    let table = Physical::default();
    let mut p = Projection::default();
    let keys = BTreeSet::from([KEY]);
    let audit = &mut p.trace.ledger.audit;
    audit.propose(
        1,
        &Source::Unit(KEY),
        "hard_pin",
        &keys,
        &keys,
        &Value::Null,
        &table,
        &p.ladders,
    );
    audit.withdrawal(2, &BTreeSet::from([READER]), keys.clone());
    accept(&mut p, &table);
    p.withdrawal
        .events
        .push(json_obj(vec![("element", json_u64(1)), ("verify_round", json_u64(2))]));
    p.withdrawal.entities = keys.clone();
    p.carry_accepted(&table, &BTreeSet::new(), &keys);
    assert!(p.trace.ledger.audit.elements.iter().all(|e| e.state == "accepted"));
    carry(&mut p, &table);
    lost(&p, "pin_missing");
    assert_eq!(p.trace.ledger.audit.elements[1].state, "accepted");
    p.withdrawal.entities.clear();
    carry(&mut p, &table);
    assert_eq!(p.trace.ledger.audit.elements[1].unavailable, Some("withdrawal_missing"));
}

#[test]
fn wp533_reset_without_a_key_retires_the_write_and_cannot_revive_it() {
    let (mut p, table, at) = nomination();
    let before = p.ladders.clone();
    p.ladders.undo(&at);
    p.retire_reset(&before);
    assert_eq!(p.trace.ledger.audit.elements[0].state, "withdrawn");
    p.ladders = before.clone();
    carry(&mut p, &table);
    assert!(!p.ladders.sites.contains_key(&at));
    p.ladders = before;
    carry(&mut p, &table);
    assert!(!p.ladders.sites.contains_key(&at));
}

#[test]
fn wp533_another_reset_does_not_cover_a_keyless_withdrawal() {
    let mut p = Projection::default();
    let table = Physical::default();
    p.trace.ledger.audit.withdrawal(1, &BTreeSet::from([READER]), BTreeSet::new());
    accept(&mut p, &table);
    p.withdrawal
        .events
        .push(json_obj(vec![("element", json_u64(0)), ("verify_round", json_u64(1))]));
    carry(&mut p, &table);
    assert_eq!(p.trace.ledger.audit.elements[0].state, "accepted");
    p.withdrawal.events[0] =
        json_obj(vec![("element", json_u64(1)), ("verify_round", json_u64(1))]);
    carry(&mut p, &table);
    lost(&p, "withdrawal_missing");
}

#[test]
fn wp533_one_missing_owner_does_not_mask_its_sibling_in_either_order() {
    for reverse in [false, true] {
        let mut p = Projection::default();
        let table = Physical::default();
        let good = site(b"/a", 10, 11);
        let lost = site(b"/b", 10, 11);
        let mut sites = [&good, &lost];
        if reverse {
            sites.reverse();
        }
        for at in sites {
            p.ladders.sites.extend(projection(at, 1).ladders.sites);
            assert!(p.ladders.advance(at));
            p.trace.ledger.audit.nomination(1, at, at, "site_write", &table, &p.ladders);
        }
        accept(&mut p, &table);
        let mut fresh = projection(&good, 3);
        fresh.resume(p.trace);
        carry(&mut fresh, &table);
        let records = &fresh.trace.ledger.audit.elements;
        assert_eq!(records[usize::from(reverse)].state, "accepted");
        assert_eq!(records[usize::from(!reverse)].unavailable, Some("site_missing"));
        assert_eq!(fresh.ladders.sites[&good].chosen(), &write(b"::acme"));
        assert!(!fresh.ladders.sites.contains_key(&lost));
    }
}

mod zz_review_carry;
