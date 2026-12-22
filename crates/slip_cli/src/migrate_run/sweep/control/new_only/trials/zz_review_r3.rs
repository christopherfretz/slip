//! Review probes, round 3: evidence merged from several readers or paths.
use super::*;

fn path(leaf: &str) -> Vec<Vec<u8>> {
    vec![b"legacy".to_vec(), leaf.as_bytes().to_vec()]
}

fn table() -> Physical {
    namespace_table(vec![entity(KEY, "legacy::detail"), entity(OTHER, "legacy::io")], None)
}

// One witnessed namespace moves and another stays. Neither the position in
// one record nor the order of two readers may hide the one that stays.
#[test]
fn zz_wp558_r3_one_staying_namespace_among_moving_ones_blocks() {
    with_table(pair(), table(), |e, at| {
        observe(e, READER, false, exact(vec![path("detail")], false));
        assert!(matches!(e.directive_form(at), Some(Form::NewOnly(_, None))));
    });
    with_table(pair(), table(), |e, at| {
        observe(e, READER, false, exact(vec![path("detail"), path("io")], false));
        blocked(e, at);
    });
    for (first, second) in [("detail", "io"), ("io", "detail")] {
        with_table(pair(), table(), |e, at| {
            observe(e, READER, false, exact(vec![path(first)], false));
            observe(e, OTHER, false, exact(vec![path(second)], false));
            blocked(e, at);
        });
    }
}

// A moving key in one reader does not clear a gap in another.
#[test]
fn zz_wp558_r3_a_moving_key_does_not_clear_an_unknown_witness() {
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
fn zz_wp558_r3_a_member_without_a_unit_beside_a_mover_blocks() {
    let mut member = entity(READER, "legacy::detail");
    member.ever_unit = false;
    namespace_trial(vec![entity(KEY, "legacy::detail"), member], None, false);
}

// A member written by two units needs both to move.
#[test]
fn zz_wp558_r3_a_member_with_two_units_needs_both_to_move() {
    let mut member = entity(READER, "legacy::detail");
    member.ever_unit = false;
    member.units.extend([KEY, Digest([99; 32])]);
    namespace_trial(vec![member], None, false);
}

// The witness names a namespace whose movers sit under an inline or
// unnamed child; a prefix-named neighbour that stays is outside it.
#[test]
fn zz_wp558_r3_child_paths_and_prefix_neighbours() {
    for child in ["legacy::detail::v1", "legacy::detail::(anonymous)", "legacy::detail::a::b"] {
        namespace_trial(
            vec![
                entity(KEY, child),
                entity(OTHER, "legacy::detail2"),
                entity(READER, "legacy::detail2::x"),
            ],
            None,
            true,
        );
        namespace_trial(vec![entity(KEY, "legacy::detail"), entity(OTHER, child)], None, false);
    }
    // The parent path itself staying does not hold the child.
    namespace_trial(vec![entity(KEY, "legacy::detail"), entity(OTHER, "legacy")], None, true);
}
