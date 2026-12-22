//! Review probes, round 4: evidence merged from several readers.
use super::*;

fn known(keys: Vec<Digest>, unkeyed: bool) -> Witness {
    Witness::Exact { keys, namespaces: vec![], unkeyed }
}

// A keyless declaration found by one reader blocks whatever the other
// readers record, in either order and whichever source reports it.
#[test]
fn zz_wp558_r4_no_reader_clears_an_unkeyed_lookup_of_another() {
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
fn zz_wp558_r4_an_unkeyed_lookup_beside_a_moving_key_blocks() {
    for (reached, witnessed) in [(true, false), (false, true)] {
        exercise(pair(), |e, at| {
            observe(e, READER, reached, known(vec![KEY], witnessed));
            blocked(e, at);
        });
    }
}

// Reached keys of every reader count, not those of the first one only.
#[test]
fn zz_wp558_r4_a_staying_reached_key_blocks_beside_a_moving_one() {
    for (first, second) in [(KEY, OTHER), (OTHER, KEY)] {
        exercise(pair(), |e, at| {
            observe_reached(e, READER, vec![first], false, known(vec![], false));
            observe_reached(e, OTHER, vec![second], false, known(vec![], false));
            blocked(e, at);
        });
    }
}

// Both positions of the unit that stays.
#[test]
fn zz_wp558_r4_every_unit_of_a_member_must_move_in_both_positions() {
    for stays in [[1; 32], [99; 32]] {
        let mut member = entity(READER, "legacy::detail");
        member.ever_unit = false;
        member.units.extend([KEY, Digest(stays)]);
        namespace_trial(vec![member], None, false);
    }
}

// An insertion offered at this semicolon but not in the image is no
// companion: there is nothing to retire and nothing incompatible.
#[test]
fn zz_wp558_r4_an_idle_insertion_does_not_withhold_the_trial() {
    exercise(Case { companion: Some(Companion::Separate), ..pair() }, |e, at| {
        let slot = e.p.ladders.sites.keys().find(|s| matches!(s, Site::Insert(_))).unwrap().clone();
        e.p.ladders.undo(&slot);
        assert_eq!(e.p.ladders.sites[&slot].number(), 0);
        assert!(matches!(e.directive_form(at), Some(Form::NewOnly(_, None))));
    });
}

// The stayer is met first, then the mover of the same path. Every other
// test of a mixed path has the mover first in key order.
#[test]
fn zz_wp558_r4_a_later_mover_does_not_replace_an_earlier_stayer() {
    let mut dependency = entity(Digest([1; 32]), "legacy::detail");
    dependency.ever_dependency = true;
    namespace_trial(vec![dependency, entity(KEY, "legacy::detail")], None, false);
}

// A member the fold keeps in its own right stays, whatever its unit does.
#[test]
fn zz_wp558_r4_a_staying_member_of_a_moving_unit_blocks() {
    let mut member = entity(OTHER, "legacy::detail");
    member.ever_unit = false;
    member.units.insert(KEY);
    namespace_trial(vec![member], None, false);
}

// A site whose rejection is not a miss of the old name gets no retry,
// and an offered retry carries the readers that asked for it.
#[test]
fn zz_wp558_r4_only_a_missing_root_is_retried_for_its_requesters() {
    exercise(pair(), |e, at| {
        let (mut c, unit) = propose(e, at);
        assert_eq!(unit.requesters, c.judgment.evidence.requests[at]);
        Rc::get_mut(&mut c.judgment).unwrap().evidence.missing_roots.clear();
        let units = e.next_units(&c, &protocol::Ledger::default());
        assert!(units.iter().all(|u| u.deltas.is_disjoint(&unit.deltas)));
    });
}

#[test]
fn zz_wp558_r4_a_blocked_site_records_its_reason() {
    exercise(pair(), |e, at| {
        observe(e, READER, true, known(vec![], false));
        let c = control(e, at, true);
        let units = e.next_units(&c, &protocol::Ledger::default());
        assert!(units.is_empty());
        assert_eq!(e.directive_forms.blocked[at], "old_directive_view_in_use");
    });
}

// A friend redeclared at namespace scope is a unit itself. The class that
// also wrote it cannot answer for it.
#[test]
fn zz_wp558_r4_a_unit_answers_for_itself_beside_a_recorded_owner() {
    let mut friend = entity(READER, "legacy::detail");
    friend.units.insert(KEY);
    with_table(pair(), namespace_table(vec![friend], None), |e, at| {
        observe(e, OTHER, false, exact(vec![witness_path("detail")], false));
        blocked(e, at);
        e.movers.insert(READER);
        assert!(matches!(e.directive_form(at), Some(Form::NewOnly(_, None))));
    });
}
