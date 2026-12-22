//! Only a complete lookup record across all readers permits a new-only trial.
use super::*;
use slip_model::migrate::{
    DirectiveEntry, DirectiveScope, DirectiveWitnessGap, DirectiveWitnessRecord as Witness,
    DirectivesFact, FactBlob, Facts, Policy, StayReason, local_unit_key,
};
use slip_reduce::fold::{EntityInfo, FoldContext};

fn observe(e: &mut Engine<'_, '_>, reader: Digest, reached_unkeyed: bool, witnesses: Witness) {
    observe_reached(e, reader, vec![], reached_unkeyed, witnesses);
}

fn observe_reached(
    e: &mut Engine<'_, '_>,
    reader: Digest,
    reached: Vec<Digest>,
    reached_unkeyed: bool,
    witnesses: Witness,
) {
    observe_at(e, 0, reader, reached, reached_unkeyed, witnesses);
}

fn observe_at(
    e: &mut Engine<'_, '_>,
    file_offset: u64,
    reader: Digest,
    reached: Vec<Digest>,
    reached_unkeyed: bool,
    witnesses: Witness,
) {
    let row = DirectivesFact {
        entries: vec![DirectiveEntry {
            file_offset,
            unit_pos: 0,
            scope: DirectiveScope::Namespace(vec![]),
            nominated: e.context.rule.from.clone(),
            reached,
            reached_unkeyed,
            witnesses,
            before_sample: vec![],
            has_more_before: false,
            before_unkeyed: false,
            before_nested_sample: vec![],
            has_more_before_nested: false,
            before_nested_unkeyed: false,
            after_sample: vec![],
            has_more_after: false,
            after_unkeyed: false,
        }],
    }
    .into_row();
    let blob = FactBlob::new(HEADER.to_vec(), vec![row]);
    let id = StoreBlobs(e.basis.store).put(&blob.to_bytes()).unwrap();
    let mut shard = Shard::from_json(
        &slip_model::json::parse(include_bytes!(
            "../../../../../../../slip_model/tests/golden/shard.json"
        ))
        .unwrap(),
    )
    .unwrap();
    shard.facts = Some(Facts { rule: e.context.rule.clone(), pp_complete: true, blobs: vec![id] });
    shard.observer = reader;
    e.p.survey.observe(e.basis.store, &shard).unwrap();
}

fn exact(namespaces: Vec<Vec<Vec<u8>>>, unkeyed: bool) -> Witness {
    Witness::Exact { keys: vec![], namespaces, unkeyed }
}

fn blocked(e: &Engine<'_, '_>, at: &Site) {
    assert!(matches!(e.directive_form(at), Some(Form::Blocked("old_directive_view_in_use"))));
}

// No keyed use can account for the block, and neither source can mask
// a missing sibling.
fn unkeyed_only(reached: bool, witnessed: bool) {
    exercise(pair(), |e, at| {
        e.p.survey = blame::Survey::default();
        observe(e, READER, reached, exact(vec![], witnessed));
        blocked(e, at);
    });
}

#[test]
fn wp558_an_unkeyed_reach_alone_preserves_the_old_view() {
    unkeyed_only(true, false);
}

#[test]
fn wp558_an_unkeyed_exact_witness_alone_preserves_the_old_view() {
    unkeyed_only(false, true);
}

fn gap(reason: DirectiveWitnessGap) {
    let unknown = Witness::Unknown { reasons: vec![reason] };
    let known = exact(vec![], false);
    for (first, second) in [(unknown.clone(), known.clone()), (known, unknown)] {
        exercise(pair(), |e, at| {
            e.p.survey = blame::Survey::default();
            observe(e, READER, false, first);
            observe(e, OTHER, false, second);
            blocked(e, at);
        });
    }
}

macro_rules! gap_test {
    ($name:ident, $reason:ident) => {
        #[test]
        fn $name() {
            gap(DirectiveWitnessGap::$reason);
        }
    };
}

gap_test!(wp558_gap_not_using_directive, NotUsingDirective);
gap_test!(wp558_gap_not_recorded, NotRecorded);
gap_test!(wp558_gap_unrecorded_source, UnrecordedSource);
gap_test!(wp558_gap_incomplete_routes, IncompleteRoutes);
gap_test!(wp558_gap_fail_closed_path, FailClosedPath);
gap_test!(wp558_gap_no_route_evidence, NoRouteEvidence);
gap_test!(wp558_gap_dependent_name, DependentName);
gap_test!(wp558_gap_unresolved_name, UnresolvedName);
gap_test!(wp558_gap_unkeyable, Unkeyable);
gap_test!(wp558_gap_implicit_lookup, ImplicitLookup);
gap_test!(wp558_gap_unrecorded_candidates, UnrecordedCandidates);

fn entity(key: Digest, path: &str) -> EntityInfo {
    EntityInfo {
        key,
        kind: slip_model::keys::KeyKind::Function,
        name: "f".into(),
        namespace_path: path.split("::").map(|s| s.as_bytes().to_vec()).collect(),
        designator: None,
        ever_dependency: false,
        ever_owned: true,
        ever_rebuilt_opening: false,
        ever_unit: true,
        units: BTreeSet::new(),
    }
}

fn namespace_table(entities: Vec<EntityInfo>, local: Option<EntityInfo>) -> Physical {
    let mut table = Physical::default();
    record_namespaces(&mut table, entities, local);
    table
}

fn record_namespaces(table: &mut Physical, entities: Vec<EntityInfo>, local: Option<EntityInfo>) {
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let scoped = local_unit_key(&READER, HEADER);
    let pin = BTreeSet::from([StayReason::S6Pin]);
    table.record_namespace_units(&FoldContext {
        rule: &rule,
        policy: &Policy::default(),
        stay_set: &BTreeMap::from([(OTHER, pin.clone()), (scoped, pin)]),
        entities: &entities.into_iter().map(|e| (e.key, e)).collect(),
        local_entities: &local.into_iter().map(|e| ((e.key, HEADER.to_vec()), e)).collect(),
        residents: &BTreeMap::new(),
        local_residents: &BTreeMap::new(),
    });
}

fn namespace_trial(entities: Vec<EntityInfo>, local: Option<EntityInfo>, allowed: bool) {
    let table = namespace_table(entities, local);
    let path = vec![b"legacy".to_vec(), b"detail".to_vec()];
    with_table(pair(), table, |e, at| {
        // Isolate the fold's stayer and dependency evidence from the live check.
        e.movers.extend([OTHER, READER, local_unit_key(&READER, HEADER)]);
        e.p.survey = blame::Survey::default();
        observe(e, READER, false, exact(vec![path], false));
        observe(e, OTHER, false, exact(vec![], false));
        if allowed {
            check_later_holds(e, at);
        } else {
            blocked(e, at);
        }
    });
}

fn check_later_holds(e: &mut Engine<'_, '_>, at: &Site) {
    assert!(matches!(e.directive_form(at), Some(Form::NewOnly(_, None))));
    e.movers.remove(&KEY);
    blocked(e, at);
}

fn later_hold(hold: impl Fn(&mut Projection)) {
    for witness in [
        Witness::Exact { keys: vec![KEY], namespaces: vec![], unkeyed: false },
        exact(vec![vec![b"legacy".to_vec(), b"detail".to_vec()]], false),
    ] {
        let table = namespace_table(vec![entity(KEY, "legacy::detail")], None);
        with_table(pair(), table, |e, at| {
            observe(e, READER, false, witness);
            assert!(matches!(e.directive_form(at), Some(Form::NewOnly(_, None))));
            hold(e.p);
            assert!(e.movers.contains(&KEY));
            blocked(e, at);
        });
    }
}

#[test]
fn wp558_a_pin_invalidates_a_moving_witness() {
    later_hold(|p| {
        p.pins.insert(KEY);
    });
}

#[test]
fn wp558_a_withdrawal_invalidates_a_moving_witness() {
    later_hold(|p| {
        p.withdrawal.entities.insert(KEY);
    });
}

#[test]
fn wp558_a_shared_hold_invalidates_a_moving_witness() {
    later_hold(|p| {
        p.shared_writes.insert(KEY);
    });
}

#[test]
fn wp558_a_reached_key_alone_blocks_the_trial() {
    exercise(pair(), |e, at| {
        observe_reached(e, READER, vec![OTHER], false, exact(vec![], false));
        blocked(e, at);
    });
}

#[test]
fn wp558_an_exact_key_alone_blocks_the_trial() {
    exercise(pair(), |e, at| {
        let witness = Witness::Exact { keys: vec![OTHER], namespaces: vec![], unkeyed: false };
        observe(e, READER, false, witness);
        blocked(e, at);
    });
}

#[test]
fn wp558_a_member_witness_follows_its_unit() {
    let mut member = entity(READER, "legacy::detail");
    member.ever_unit = false;
    namespace_trial(vec![member.clone()], None, false);
    member.units.insert(KEY);
    namespace_trial(vec![member], None, true);
}

#[test]
fn wp558_a_namespace_witness_without_a_known_mover_blocks_the_trial() {
    namespace_trial(vec![], None, false);
    namespace_trial(vec![entity(KEY, "legacy::detail_extra")], None, false);
}

#[test]
fn wp558_a_staying_namespace_witness_alone_blocks_the_trial() {
    namespace_trial(vec![entity(OTHER, "legacy::detail")], None, false);
}

#[test]
fn wp558_a_moving_descendant_and_a_staying_sibling_allow_the_trial() {
    namespace_trial(
        vec![entity(KEY, "legacy::detail::sub"), entity(OTHER, "legacy::detail_extra")],
        None,
        true,
    );
}

#[test]
fn wp558_a_staying_descendant_blocks_even_with_a_direct_mover() {
    namespace_trial(
        vec![entity(KEY, "legacy::detail"), entity(OTHER, "legacy::detail::sub")],
        None,
        false,
    );
}

#[test]
fn wp558_a_staying_peer_blocks_even_with_a_direct_mover() {
    namespace_trial(
        vec![entity(OTHER, "legacy::detail"), entity(KEY, "legacy::detail")],
        None,
        false,
    );
}

#[test]
fn wp558_a_local_stayer_uses_its_file_scoped_key() {
    namespace_trial(
        vec![entity(KEY, "legacy::detail")],
        Some(entity(READER, "legacy::detail")),
        false,
    );
}

#[test]
fn wp558_a_dependency_never_certifies_a_moving_namespace() {
    let mut dependency = entity(READER, "legacy::detail");
    dependency.ever_dependency = true;
    namespace_trial(vec![entity(KEY, "legacy::detail"), dependency], None, false);
}

fn witness_path(leaf: &str) -> Vec<Vec<u8>> {
    vec![b"legacy".to_vec(), leaf.as_bytes().to_vec()]
}

fn mixed_table() -> Physical {
    namespace_table(vec![entity(KEY, "legacy::detail"), entity(OTHER, "legacy::io")], None)
}

// One witnessed namespace moves and another stays. Neither the position in
// one record nor the order of two readers may hide the one that stays.
#[test]
fn wp558_one_staying_namespace_among_moving_ones_blocks() {
    with_table(pair(), mixed_table(), |e, at| {
        observe(e, READER, false, exact(vec![witness_path("detail")], false));
        assert!(matches!(e.directive_form(at), Some(Form::NewOnly(_, None))));
    });
    // The wire record requires ascending paths. Swap which one stays
    // to check both positions, then swap the order of separate readers.
    let reversed =
        namespace_table(vec![entity(OTHER, "legacy::detail"), entity(KEY, "legacy::io")], None);
    for table in [mixed_table(), reversed] {
        with_table(pair(), table, |e, at| {
            let paths = vec![witness_path("detail"), witness_path("io")];
            observe(e, READER, false, exact(paths, false));
            blocked(e, at);
        });
    }
    for (first, second) in [("detail", "io"), ("io", "detail")] {
        with_table(pair(), mixed_table(), |e, at| {
            observe(e, READER, false, exact(vec![witness_path(first)], false));
            observe(e, OTHER, false, exact(vec![witness_path(second)], false));
            blocked(e, at);
        });
    }
}

// A moving key in one reader does not clear a gap in another.
#[test]
fn wp558_a_moving_key_does_not_clear_an_unknown_witness() {
    let known = Witness::Exact { keys: vec![KEY], namespaces: vec![], unkeyed: false };
    let unknown = Witness::Unknown { reasons: vec![DirectiveWitnessGap::DependentName] };
    for (first, second) in [(known.clone(), unknown.clone()), (unknown, known)] {
        exercise(pair(), |e, at| {
            observe(e, READER, false, first);
            observe(e, OTHER, false, second);
            blocked(e, at);
        });
    }
}

// A member with no recorded unit, beside a mover in the same namespace.
#[test]
fn wp558_a_member_without_a_unit_beside_a_mover_blocks() {
    let mut member = entity(READER, "legacy::detail");
    member.ever_unit = false;
    namespace_trial(vec![entity(KEY, "legacy::detail"), member], None, false);
}

// A member written by two units needs both to move.
#[test]
fn wp558_a_member_with_two_units_needs_both_to_move() {
    let mut member = entity(READER, "legacy::detail");
    member.ever_unit = false;
    member.units.extend([KEY, Digest([99; 32])]);
    namespace_trial(vec![member], None, false);
}

// Both positions of the unit that stays.
#[test]
fn wp558_every_unit_of_a_member_must_move_in_both_positions() {
    for stays in [[1; 32], [99; 32]] {
        let mut member = entity(READER, "legacy::detail");
        member.ever_unit = false;
        member.units.extend([KEY, Digest(stays)]);
        namespace_trial(vec![member], None, false);
    }
}

// The stayer is met first, then the mover of the same path. Every other
// test of a mixed path has the mover first in key order.
#[test]
fn wp558_a_later_mover_does_not_replace_an_earlier_stayer() {
    let mut dependency = entity(Digest([1; 32]), "legacy::detail");
    dependency.ever_dependency = true;
    namespace_trial(vec![dependency, entity(KEY, "legacy::detail")], None, false);
}

// A member the fold keeps in its own right stays, whatever its unit does.
#[test]
fn wp558_a_staying_member_of_a_moving_unit_blocks() {
    let mut member = entity(OTHER, "legacy::detail");
    member.ever_unit = false;
    member.units.insert(KEY);
    namespace_trial(vec![member], None, false);
}

// The same for a declaration of a dependency, owned elsewhere or not.
#[test]
fn wp558_a_dependency_blocks_whatever_unit_it_records() {
    for ever_owned in [true, false] {
        for ever_unit in [true, false] {
            let mut dependency = entity(KEY, "legacy::detail");
            dependency.ever_dependency = true;
            dependency.ever_owned = ever_owned;
            dependency.ever_unit = ever_unit;
            dependency.units.insert(KEY);
            namespace_trial(vec![dependency], None, false);
        }
    }
}

// A friend redeclared at namespace scope is a unit itself. The class that
// also wrote it cannot answer for it.
#[test]
fn wp558_a_unit_answers_for_itself_beside_a_recorded_owner() {
    for owner in [KEY, Digest([99; 32])] {
        let mut friend = entity(READER, "legacy::detail");
        friend.units.insert(owner);
        with_table(pair(), namespace_table(vec![friend], None), |e, at| {
            observe(e, OTHER, false, exact(vec![witness_path("detail")], false));
            blocked(e, at);
            e.movers.insert(READER);
            assert!(matches!(e.directive_form(at), Some(Form::NewOnly(_, None))));
        });
    }
}

#[test]
fn wp558_a_new_inventory_forgets_the_earlier_one() {
    let mut table = namespace_table(vec![entity(OTHER, "legacy::detail")], None);
    record_namespaces(&mut table, vec![entity(KEY, "legacy::detail")], None);
    with_table(pair(), table, |e, at| {
        observe(e, READER, false, exact(vec![witness_path("detail")], false));
        assert!(matches!(e.directive_form(at), Some(Form::NewOnly(_, None))));
    });
}

fn known(keys: Vec<Digest>, unkeyed: bool) -> Witness {
    Witness::Exact { keys, namespaces: vec![], unkeyed }
}

// A keyless declaration found by one reader blocks whatever the other
// readers record, in either order and whichever source reports it.
#[test]
fn wp558_no_reader_clears_an_unkeyed_lookup_of_another() {
    for (reached, witnessed) in [(true, false), (false, true)] {
        for unkeyed_first in [true, false] {
            exercise(pair(), |e, at| {
                for (reader, here) in [(READER, unkeyed_first), (OTHER, !unkeyed_first)] {
                    observe(e, reader, reached && here, known(vec![], witnessed && here));
                }
                blocked(e, at);
            });
            exercise(pair(), |e, at| {
                for (reader, here) in [(READER, unkeyed_first), (OTHER, !unkeyed_first)] {
                    observe(e, reader, reached && here, known(vec![KEY], witnessed && here));
                }
                blocked(e, at);
            });
        }
    }
}

// A moving key in the same record does not hide the keyless lookup.
#[test]
fn wp558_an_unkeyed_lookup_beside_a_moving_key_blocks() {
    for (reached, witnessed) in [(true, false), (false, true)] {
        exercise(pair(), |e, at| {
            observe(e, READER, reached, known(vec![KEY], witnessed));
            blocked(e, at);
        });
    }
}

// Reached keys of every reader count, not those of the first one only.
#[test]
fn wp558_a_staying_reached_key_blocks_beside_a_moving_one() {
    for (first, second) in [(KEY, OTHER), (OTHER, KEY)] {
        exercise(pair(), |e, at| {
            observe_reached(e, READER, vec![first], false, known(vec![], false));
            observe_reached(e, OTHER, vec![second], false, known(vec![], false));
            blocked(e, at);
        });
    }
}

// A moving and a staying key at every pair of places: either reader,
// reached or witnessed, in one list or in two. The stayer sorts on either
// side of the mover.
#[test]
fn wp558_a_staying_key_blocks_from_any_record_and_source() {
    let trial = |keys: [Digest; 2], places: [usize; 2], allowed: bool| {
        exercise(pair(), |e, at| {
            let mut lists = vec![BTreeSet::new(); 4];
            for (key, place) in keys.into_iter().zip(places) {
                lists[place].insert(key);
            }
            let mut lists = lists.into_iter().map(|keys| keys.into_iter().collect::<Vec<_>>());
            for reader in [READER, OTHER] {
                let reached = lists.next().unwrap();
                observe_reached(e, reader, reached, false, known(lists.next().unwrap(), false));
            }
            if allowed {
                assert!(matches!(e.directive_form(at), Some(Form::NewOnly(_, None))));
            } else {
                blocked(e, at);
            }
        });
    };
    for mover in 0..4 {
        for stayer in 0..4 {
            trial([KEY, KEY], [mover, stayer], true);
            for stays in [[1; 32], [99; 32]] {
                trial([KEY, Digest(stays)], [mover, stayer], false);
            }
        }
    }
}

// The lookups of another directive in the file are not this one's.
#[test]
fn wp558_lookups_of_another_directive_do_not_withhold_the_trial() {
    exercise(pair(), |e, at| {
        observe_at(e, 30, READER, vec![OTHER], true, known(vec![OTHER], true));
        assert!(matches!(e.directive_form(at), Some(Form::NewOnly(_, None))));
        observe_at(e, 0, OTHER, vec![OTHER], false, known(vec![], false));
        blocked(e, at);
    });
}

#[test]
fn wp558_a_blocked_site_records_its_latest_reason() {
    exercise(Case { companion: Some(Companion::Different), ..pair() }, |e, at| {
        let c = control(e, at, true);
        assert!(e.next_units(&c, &protocol::Ledger::default()).is_empty());
        assert_eq!(e.directive_forms.blocked[at], "incompatible_directive_insertion");
        observe(e, READER, true, known(vec![], false));
        assert!(e.next_units(&c, &protocol::Ledger::default()).is_empty());
        assert_eq!(e.directive_forms.blocked[at], "old_directive_view_in_use");
    });
}
