//! `spec/edits.md` §10.5, the `not_parsed at residue` line: the first error
//! point the report keeps for a `not_parsed` observer
//! (`Report::record_first_error_point`), and the guards that keep it to the
//! observer's own shard and to a sidecar that names every error.

use slip_model::{DiagnosticPoint, FileRef, MigrationDiagnostic};

use super::{
    BINDING, Declared, MAP_OK, Report, Shard, State, Status, d, header, map_of, state,
    unparsed_shard,
};

const FILE: &[u8] = b"/s/dep.h";
const MAIN: &[u8] = b"/s/main.cpp";

/// A `diagnosed` verify shard of observer `obs` with `errors` errors and
/// one input, `FILE`, of 64 bytes.
fn diagnosed(obs: u8, errors: u64) -> Shard {
    let mut s = unparsed_shard(obs, Status::Diagnosed, "dep.h:1:30: error: x");
    s.outcome.errors = errors;
    s.inputs = Some(vec![FileRef { path: FILE.to_vec(), size: 64, content: d(0xc0) }]);
    s.validate().expect("a valid shard");
    s
}

/// `n` sidecar entries, the first at byte `first` of input 0.
fn entries(n: usize, first: u32) -> Vec<MigrationDiagnostic> {
    (0..n)
        .map(|i| MigrationDiagnostic {
            primary: DiagnosticPoint { input: 0, offset: first + i as u32 },
            candidates: vec![],
        })
        .collect()
}

/// The report after observer 1 is folded at position 0 from `shard` and
/// `map`, then given `recorded` and `entries` as its first error.
fn first_errors(
    shard: &Shard,
    map: Option<slip_verify::run::MapShard>,
    recorded: &Shard,
    entries: &[MigrationDiagnostic],
) -> Vec<(u64, Vec<u8>, u64)> {
    let mut r = Report::new(header(vec![], 1), &Declared::none());
    r.add_at(0, &d(1), MAIN, Some(shard), map);
    r.record_first_error_point(0, recorded, entries);
    r.not_parsed_first_errors().map(|(p, f, o)| (p, f.to_vec(), o)).collect()
}

// The control: one error, one entry, the observer's own shard.
#[test]
fn s10_5_first_error_point_of_a_not_parsed_observer() {
    let s = diagnosed(1, 1);
    assert_eq!(first_errors(&s, MAP_OK, &s, &entries(1, 29)), vec![(0, FILE.to_vec(), 29)]);
    let s = diagnosed(1, 3);
    assert_eq!(first_errors(&s, MAP_OK, &s, &entries(3, 7)), vec![(0, FILE.to_vec(), 7)]);
}

// Review round 2 (reviewer's note): Kiln's reader leaves out an error whose
// point it cannot place, so a sidecar with fewer entries than the shard's
// errors may start at a later error. No point is kept then.
#[test]
fn s10_5_first_error_point_needs_an_entry_per_error() {
    let s = diagnosed(1, 2);
    assert_eq!(first_errors(&s, MAP_OK, &s, &entries(1, 29)), vec![]);
    let s = diagnosed(1, 3);
    assert_eq!(first_errors(&s, MAP_OK, &s, &entries(2, 29)), vec![]);
    assert_eq!(first_errors(&s, MAP_OK, &s, &entries(3, 29)), vec![(0, FILE.to_vec(), 29)]);
}

// Review round 2 (F6, M10): the point is the observer's only when the shard
// that carries it is one the run believes for that observer: another
// observer's, another round's, or one bound to other declared changes
// keeps no point, even though the observer itself is `not_parsed`.
#[test]
fn s10_5_first_error_point_of_another_shard_is_not_kept() {
    let own = diagnosed(1, 1);
    let at = entries(1, 29);
    let other_observer = diagnosed(2, 1);
    let mut other_round = diagnosed(1, 1);
    other_round.round += 1;
    let mut other_binding = diagnosed(1, 1);
    other_binding.binding = Some(slip_model::Binding { declared: d(0x0f), ..BINDING });
    for (why, shard) in [
        ("another observer's", &other_observer),
        ("another round's", &other_round),
        ("bound to other declared changes", &other_binding),
    ] {
        assert_eq!(first_errors(&own, MAP_OK, shard, &at), vec![], "a shard {why}");
    }
}

// Only a `not_parsed` observer keeps a point: with its map shard unusable
// the same shard makes the observer `never_parsed`, which the line does not
// name.
#[test]
fn s10_5_first_error_point_only_for_not_parsed() {
    let s = diagnosed(1, 1);
    for map in [None, Some(map_of(Status::Diagnosed))] {
        assert_eq!(state(Some(&s), map), State::NeverParsed, "map {map:?}");
        assert_eq!(first_errors(&s, map, &s, &entries(1, 29)), vec![], "map {map:?}");
    }
}
