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

fn alias_table() -> (Physical, slip_model::migrate::MigrateRule, Site) {
    use slip_model::designator::{Designator, DesignatorHow};
    use slip_model::keys::Name;
    use slip_model::migrate::MigrateRule;
    use slip_reduce::fold::DeclarationRoot;
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let mut table = Physical::default();
    table.names.insert(
        KEY,
        (
            rule.from.clone(),
            Designator {
                scope: vec![],
                name: Name::Identifier(b"f".to_vec()),
                spelling: b"f".to_vec(),
                how: DesignatorHow::Declared,
            },
        ),
    );
    table
        .old_names
        .entry(b"/use.cpp".to_vec())
        .or_default()
        .insert((10, 14), BTreeSet::from([(KEY, KEY)]));
    table.roots.insert(
        b"/file".to_vec(),
        vec![DeclarationRoot {
            open: 10,
            end: 91,
            units: BTreeSet::from([KEY]),
            sites: BTreeSet::from([(10, 16)]),
        }],
    );
    table.root_closes.insert(b"/file".to_vec(), BTreeMap::from([(10, (90, 91))]));
    (table, rule, site(b"/use.cpp", 10, 14))
}

fn before_alias(origin: &Site) -> Projection {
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
    p
}

fn alias_projection(
    table: &Physical,
    rule: &slip_model::migrate::MigrateRule,
    origin: &Site,
    prior_ranks: u32,
) -> (Projection, Site) {
    let mut p = before_alias(origin);
    for rank in 2..(2 + prior_ranks) {
        let blocker = Insertion { path: b"/file".to_vec(), at: 91, side: Side::After, rank };
        assert!(p.ladders.insert_repair(
            &[(blocker, TokenRange { lo: 90, hi: 91 }, format!("/*{rank}*/").into_bytes())],
            READER,
        ));
    }
    let target = import_alias(&mut p, table, rule, origin);
    (p, target)
}

fn import_alias(
    p: &mut Projection,
    table: &Physical,
    rule: &slip_model::migrate::MigrateRule,
    origin: &Site,
) -> Site {
    let movers = BTreeSet::from([KEY]);
    assert!(p.step(
        &BTreeMap::from([(origin.clone(), "diagnostic")]),
        1,
        false,
        &movers,
        Some(Context { table, rule }),
    ));
    p.trials
        .live_slots()
        .find(|s| matches!(s, Site::Insert(_)))
        .unwrap_or_else(|| panic!("alias import slot: {:?}", p.trials.records))
        .clone()
}

fn alias_import() -> (Projection, Physical, slip_model::migrate::MigrateRule, Site, Site) {
    let (table, rule, origin) = alias_table();
    let (mut p, target) = alias_projection(&table, &rule, &origin, 0);
    assert_eq!(p.trace.ledger.audit.elements[0].kind, "old_spelling_alias");
    assert_eq!(p.trace.ledger.audit.elements[0].change.as_ref(), Some(&target));
    accept(&mut p, &table);
    assert!(p.trace.ledger.audit.elements[0].retained.as_ref().unwrap().offer.is_none());
    (p, table, rule, origin, target)
}

#[test]
fn wp533_non_offer_alias_import_missing_in_new_map_is_unavailable() {
    let (p, table, _, _, _) = alias_import();
    let mut fresh = Projection::default();
    fresh.resume(p.trace);
    carry(&mut fresh, &table);
    lost(&fresh, "site_missing");
}

#[test]
fn wp533_non_offer_alias_import_relocates_when_rank_changes() {
    let (p, table, rule, origin, old_slot) = alias_import();
    let (mut fresh, moved) = alias_projection(&table, &rule, &origin, 3);
    assert_ne!(old_slot, moved, "regenerated alias import must occupy a different rank");
    fresh.resume(p.trace);
    carry(&mut fresh, &table);
    let e = &fresh.trace.ledger.audit.elements[0];
    assert_eq!(e.state, "accepted");
    assert_eq!(e.change.as_ref(), Some(&moved));
}

#[test]
fn wp533_non_offer_alias_import_dropped_or_changed_choice_is_unavailable() {
    // Dropped slot: kills V9 (dropped-slot guard in Retained::matches) and V10.
    let (mut p, table, _, origin, target) = alias_import();
    p.ladders.dropped.insert(target, origin);
    carry(&mut p, &table);
    lost(&p, "choice_changed");

    // Non-dropped slot with changed participants: kills V10 independently.
    let (mut p, table, _, _, _) = alias_import();
    p.carry_accepted(&table, &BTreeSet::from([KEY]), &BTreeSet::new());
    lost(&p, "choice_changed");
}

fn withdrawal_track(reader: Digest, file: &[u8]) -> crate::migrate_run::UnitTrack {
    crate::migrate_run::UnitTrack {
        pending_sites: None,
        observer: reader,
        main_path: file.to_vec(),
        round0_status: Status::Ok,
        inputs: BTreeSet::from([file.to_vec()]),
        refusal_reasons: BTreeSet::new(),
        proposed_edits_last_round: false,
        survey_indeterminate: BTreeMap::new(),
        paired_routes: 0,
        udir_witness: BTreeMap::new(),
        rounds: vec![],
    }
}

#[test]
fn wp533_decide_withdrawal_kept_reset_retires_accepted_keyless_retarget() {
    let (mut p, table, at) = nomination();
    let tracks = [withdrawal_track(READER, b"/file")];
    let mut verdict = publication::Verdict { checked: true, verify_round: 2, ..Default::default() };
    verdict.rejected.entry(READER).or_default();
    let movers = BTreeSet::from([KEY]);
    assert!(p.propose_withdrawal(
        &tracks,
        &verdict,
        &table,
        &movers,
        1,
        withdraw::Refuted::default()
    ));
    assert_eq!(p.ladders.sites[&at].number(), 0);
    // Kept reset (no harmed readers): decide_withdrawal returns false and retires the write.
    assert!(!p.decide_withdrawal());
    assert_eq!(p.trace.ledger.audit.elements[0].state, "withdrawn");
    carry(&mut p, &table);
    assert_eq!(p.ladders.sites[&at].number(), 0);
}

#[test]
fn wp533_propose_withdrawal_settled_reset_retires_accepted_keyless_retarget() {
    let (mut p, table, at) = nomination();
    let verdict = publication::Verdict { checked: true, verify_round: 2, ..Default::default() };
    let movers = BTreeSet::from([KEY]);
    let slots = withdraw::Refuted { keys: BTreeSet::from([KEY]), ..Default::default() };
    // Empty readers + entity-only reset settles immediately inside propose_withdrawal.
    assert!(p.propose_withdrawal(&[], &verdict, &table, &movers, 1, slots));
    assert_eq!(p.ladders.sites[&at].number(), 0);
    assert_eq!(p.trace.ledger.audit.elements[0].state, "withdrawn");
    carry(&mut p, &table);
    assert_eq!(p.ladders.sites[&at].number(), 0);
}

#[test]
fn wp533_harmful_withdrawal_rollback_restores_and_reapplies_keyless_retarget() {
    let (mut p, table, at) = nomination();
    let tracks = [withdrawal_track(READER, b"/file")];
    let mut verdict = publication::Verdict { checked: true, verify_round: 2, ..Default::default() };
    verdict.rejected.entry(READER).or_default();
    let movers = BTreeSet::from([KEY]);
    assert!(p.propose_withdrawal(
        &tracks,
        &verdict,
        &table,
        &movers,
        1,
        withdraw::Refuted::default()
    ));
    assert_eq!(p.ladders.sites[&at].number(), 0);
    // Mark the withdrawal trial harmful so decide_withdrawal rolls it back and sets restored.
    p.trace.ledger.audit.elements[1].harmed.insert(Digest([99; 32]));
    p.last_round = 3;
    assert!(p.decide_withdrawal());
    assert!(p.restored, "harmful withdrawal rollback must mark projection restored");
    if p.trace.replacement.is_none() && std::mem::take(&mut p.restored) {
        carry(&mut p, &table);
    }
    assert_eq!(p.ladders.sites[&at].number(), 1);
    assert_eq!(p.ladders.sites[&at].chosen(), &write(b"::acme"));
    assert_eq!(p.trace.ledger.audit.elements[0].reapplied, 1);
}

#[test]
fn wp533_terminal_restore_best_restores_and_reapplies_keyless_retarget() {
    let at = site(b"/file", 16, 22);
    let Site::Range(r) = &at else { unreachable!() };
    let mut p = projection(&at, 1);
    let mut table = Physical::default();
    table
        .directives
        .entry(r.path.clone())
        .or_default()
        .entry((0, 23))
        .or_default()
        .insert((16, 22, KEY, true));
    // Save an earlier baseline BEFORE the keyless retarget is applied (rung 0).
    p.trace.ledger.complete = true;
    p.trace.ledger.previous = Some(super::super::tests::image(1, &[]));
    p.last_round = 1;
    p.save_best(&BTreeSet::new(), &blame::Round::default(), &table, &BTreeSet::new());
    // Now advance and accept the keyless retarget.
    assert!(p.ladders.advance(&at));
    p.ladders.nominations.insert(r.clone(), READER);
    p.guards.insert(at.clone(), (KEY, "legacy".into()));
    p.trace.ledger.audit.nomination(2, &at, &at, "directive_retarget", &table, &p.ladders);
    accept(&mut p, &table);
    // Terminal selection restores the earlier projection (rung 0) and sets restored = true.
    assert!(p.select_best(&BTreeSet::new()));
    assert!(p.restored, "restore_best must mark projection restored");
    assert_eq!(p.ladders.sites[&at].number(), 0);
    if p.trace.replacement.is_none() && std::mem::take(&mut p.restored) {
        carry(&mut p, &table);
    }
    assert_eq!(p.ladders.sites[&at].number(), 1);
    assert_eq!(p.ladders.sites[&at].chosen(), &write(b"::acme"));
    assert_eq!(p.trace.ledger.audit.elements[0].reapplied, 1);
}

fn save_image(p: &mut Projection, table: &Physical) {
    p.trace.ledger.complete = true;
    p.trace.ledger.previous = Some(super::super::tests::image(1, &[]));
    p.last_round = 1;
    p.save_best(&BTreeSet::new(), &blame::Round::default(), table, &BTreeSet::new());
    assert!(p.trace.saved.is_some());
}

fn restore_image(p: &mut Projection, table: &Physical) {
    assert!(p.select_best(&BTreeSet::new()));
    assert!(p.trace.replacement.is_none(), "the image must return without a new plan");
    assert!(std::mem::take(&mut p.restored), "restore_best must mark projection restored");
    carry(p, table);
}

fn accepted_are_applied(p: &Projection) {
    for e in p.trace.ledger.audit.elements.iter().filter(|e| e.state == "accepted") {
        let slots = e.slots(&p.trials);
        let applied = !slots.is_empty()
            && slots.iter().all(|at| {
                !p.ladders.dropped.contains_key(at)
                    && p.trials.live_slots().any(|live| live == at)
                    && p.ladders.sites.get(at).is_some_and(|l| l.number() != 0)
            });
        assert!(applied, "element {} ({}) is accepted but absent from the image", e.id, e.kind);
    }
}

// spec/landed/migrate/WP-533.md "Comparison and restart": the restored
// image has no slot for a later import, and only a new vote may add one.
#[test]
fn wp533_terminal_restore_makes_a_later_alias_import_unavailable() {
    let (table, rule, origin) = alias_table();
    let mut p = before_alias(&origin);
    save_image(&mut p, &table);
    let target = import_alias(&mut p, &table, &rule, &origin);
    accept(&mut p, &table);
    let e = &p.trace.ledger.audit.elements[0];
    assert_eq!((e.kind, e.state), ("old_spelling_alias", "accepted"));
    assert!(e.retained.as_ref().unwrap().offer.is_none());
    assert_eq!(p.ladders.sites[&target].number(), 1);

    restore_image(&mut p, &table);
    accepted_are_applied(&p);
    lost(&p, "site_missing");
    assert!(p.trials.live_slots().all(|at| *at != target), "a lost import must not stay live");
    assert!(p.ladders.sites.get(&target).is_none_or(|l| l.number() == 0));
}

// The same section: an import that the restored image contains survives.
#[test]
fn wp533_terminal_restore_keeps_an_earlier_alias_import() {
    let (mut p, table, _, _, target) = alias_import();
    save_image(&mut p, &table);

    restore_image(&mut p, &table);
    accepted_are_applied(&p);
    let e = &p.trace.ledger.audit.elements[0];
    assert_eq!((e.kind, e.state), ("old_spelling_alias", "accepted"));
    assert_eq!(e.json().get("unavailable_reason"), None);
    assert_eq!(e.change.as_ref(), Some(&target));
    assert!(p.trials.live_slots().any(|at| *at == target));
    assert_eq!(p.ladders.sites[&target].number(), 1);
}

#[test]
fn wp533_transition_rollback_restores_and_reapplies_keyless_retarget() {
    let moving = Digest([71; 32]);
    let other = Digest([72; 32]);
    let origin = site(b"/pin.cpp", 42, 43);
    let victim = site(b"/pin.cpp", 120, 126);
    let at = site(b"/file", 16, 22);
    let Site::Range(r) = &at else { unreachable!() };
    let mut offers = Proposals::default();
    offers.observe(origin.clone(), &[moving], Reason::SpellRejected);
    offers.add(Proposal {
        site: victim.clone(),
        subjects: vec![moving],
        rungs: vec![(1, write(b"acme::v"))],
        unit: vec![],
    });
    offers.add(Proposal {
        site: at.clone(),
        subjects: vec![KEY],
        rungs: vec![(1, write(b"::acme")), (2, write(b"::other"))],
        unit: vec![],
    });
    let mut p = Projection {
        ladders: offers.reduce(|_, _| Base { rank: 0, start: true }),
        ..Projection::default()
    };
    let mut table = Physical::default();
    table
        .directives
        .entry(r.path.clone())
        .or_default()
        .entry((0, 23))
        .or_default()
        .insert((16, 22, KEY, true));
    let rule = slip_model::migrate::MigrateRule::parse("legacy", "acme").unwrap();
    let cx = Context { table: &table, rule: &rule };
    let movers = BTreeSet::from([moving, other]);
    let mut transition = Transition::default();

    // Confirm victim and snapshot `before` while `at` is still at rung 0.
    p.last_round = 1;
    p.checked_slots.insert(victim.clone(), SiteAnswer::Confirmed);
    p.blame.push(json_obj(vec![]));
    let batch = Batch {
        failures: BTreeMap::from([(origin.clone(), "diagnostic")]),
        evidence_round: Some(1),
        ..Default::default()
    };
    assert!(transition.compare(&mut p, &batch.failures, &table, true).is_none());
    assert!(transition.apply(&mut p, &batch, 1, cx, &movers));
    assert_eq!(p.pins, BTreeSet::from([moving]));

    // Accept the keyless retarget on the post-snapshot ladders.
    assert!(p.ladders.advance(&at));
    p.ladders.nominations.insert(r.clone(), READER);
    p.guards.insert(at.clone(), (KEY, "legacy".into()));
    p.trace.ledger.audit.nomination(2, &at, &at, "directive_retarget", &table, &p.ladders);
    accept(&mut p, &table);

    // Victim breaks under `moving`'s pin -> Transition::compare rolls back to `before`.
    p.last_round = 2;
    p.checked_slots.insert(victim.clone(), SiteAnswer::Refuted);
    p.blame.push(json_obj(vec![]));
    let failures = BTreeMap::from([(victim, "binding")]);
    assert!(transition.compare(&mut p, &failures, &table, true).is_some());
    assert!(p.restored, "transition rollback must mark projection restored");
    assert_eq!(p.ladders.sites[&at].number(), 0);
    if p.trace.replacement.is_none() && std::mem::take(&mut p.restored) {
        carry(&mut p, &table);
    }
    assert_eq!(p.ladders.sites[&at].number(), 1);
    assert_eq!(p.ladders.sites[&at].chosen(), &write(b"::acme"));
    assert_eq!(
        p.trace
            .ledger
            .audit
            .elements
            .iter()
            .find(|e| e.kind == "directive_retarget")
            .unwrap()
            .reapplied,
        1
    );
}
