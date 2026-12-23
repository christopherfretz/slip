//! Tests for `slip_model::landings` (`spec/landed/edits/WP-154.md` §5.2, §8.2):
//! post-image landings of spelled and dependent pieces without reading files.

use slip_model::designator::{Designator, DesignatorHow};
use slip_model::edits::{KeyId, Piece, Place, tiers};
use slip_model::editset::{Edit, EditSet, SCHEME, SetState};
use slip_model::keys::Name;
use slip_model::landings::{DependentLanding, SpelledLanding, landings, layout};
use slip_model::wire::Encoder;
use slip_model::{Digest, FileRef};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn file(path: &[u8], size: u64, tag: u8) -> FileRef {
    FileRef { path: path.to_vec(), size, content: d(tag) }
}

fn edit(file: u64, lo: u64, hi: u64, pieces: Vec<Piece>) -> Edit {
    Edit {
        file,
        lo,
        hi,
        pieces,
        subjects: vec![],
        tiers: tiers::T0,
        macro_site: None,
        notes: vec![],
        observers: 1,
        votes: 1,
        first: vec![d(0xa0)],
    }
}

fn make_set(files: Vec<FileRef>, mut edits: Vec<Edit>) -> EditSet {
    edits.sort_by_key(|e| (e.file, e.lo, e.hi));
    let set = EditSet {
        scheme: SCHEME,
        plan: d(1),
        round: 1,
        transform: d(2),
        basis: d(3),
        state: SetState::Accepted,
        files,
        subjects: vec![],
        rules: vec![],
        edits,
        groups: vec![],
        changed: vec![],
        kept: vec![],
        unresolved: vec![],
        refusals: vec![],
        reports: vec![],
        failures: vec![],
        unparsed: vec![],
        counters: vec![],
        instances: vec![],
        unresolved_reasons: vec![],
        insertions: slip_model::editset::SetInsertions::default(),
        pins: Vec::new(),
        residue: Vec::new(),
        flat: None,
    };
    set.validate().expect("valid test edit set");
    set
}

// WP-154 §8.2: a dependent token after an edit of another length on the same
// line shifts by the length difference (both growth and shrinkage).
#[test]
fn token_shifts_after_earlier_edit_of_different_length() {
    // Pre-image: file 0 has 40 bytes.
    // Edit 0 at [2, 5) (len 3) -> literal "abcdefg" (len 7): delta = +4.
    // Edit 1 at [10, 12) (len 2) -> dependent "longer" (was "ab", len 6): lands at [14, 20).
    // Edit 2 at [25, 30) (len 5) -> literal "x" (len 1): delta = -4 (cumulative +4 + 4 - 4 = +4).
    // Edit 3 at [35, 36) (len 1) -> dependent "q" (was "p", len 1): lands at [39, 40).
    let set = make_set(
        vec![file(b"/s/a.h", 40, 1)],
        vec![
            edit(0, 2, 5, vec![Piece::Literal(b"abcdefg".to_vec())]),
            edit(
                0,
                10,
                12,
                vec![Piece::Dependent { text: b"longer".to_vec(), was: b"ab".to_vec() }],
            ),
            edit(0, 25, 30, vec![Piece::Literal(b"x".to_vec())]),
            edit(0, 35, 36, vec![Piece::Dependent { text: b"q".to_vec(), was: b"p".to_vec() }]),
        ],
    );
    let got = landings(&set).unwrap();
    assert!(got.spelled.is_empty());
    assert_eq!(
        got.dependent,
        vec![
            DependentLanding {
                file: 0,
                lo: 14,
                hi: 20,
                was: b"ab".to_vec(),
                now: b"longer".to_vec(),
                edit: 1,
            },
            DependentLanding {
                file: 0,
                lo: 39,
                hi: 40,
                was: b"p".to_vec(),
                now: b"q".to_vec(),
                edit: 3,
            },
        ]
    );
}

// WP-154 §8.2: a dependent token carried by a copy has two landings (at its own
// place and inside the copy), each with the exact post-image offsets and the
// same originating edit index.
#[test]
fn token_carried_by_copy_has_two_landings() {
    // File 0 (size 30):
    //   Edit 0: [5, 6) -> dependent "h" (was "f") (len 1, delta 0)
    //   Edit 1: [20, 22) -> literal "PRE" (3) + copy(0, [2, 10)) (len 8, carries edit 0 at offset +3) + literal "POST" (4)
    // Landings of edit 0:
    //   1) at own place: [5, 6)
    //   2) inside edit 1: edit 1 starts at 20; "PRE" is [20, 23); copy starts at 23 copying [2, 10),
    //      so [5, 6) inside [2, 10) is at +3 from copy start => [26, 27)!
    let set = make_set(
        vec![file(b"/s/a.h", 30, 1)],
        vec![
            edit(0, 5, 6, vec![Piece::Dependent { text: b"h".to_vec(), was: b"f".to_vec() }]),
            edit(
                0,
                20,
                22,
                vec![
                    Piece::Literal(b"PRE".to_vec()),
                    Piece::Copy(Place { file: 0, lo: 2, hi: 10 }),
                    Piece::Literal(b"POST".to_vec()),
                ],
            ),
        ],
    );
    let got = landings(&set).unwrap();
    assert_eq!(
        got.dependent,
        vec![
            DependentLanding {
                file: 0,
                lo: 5,
                hi: 6,
                was: b"f".to_vec(),
                now: b"h".to_vec(),
                edit: 0,
            },
            DependentLanding {
                file: 0,
                lo: 26,
                hi: 27,
                was: b"f".to_vec(),
                now: b"h".to_vec(),
                edit: 0,
            },
        ]
    );
}

// WP-154 §8.2: a dependent token inside an outer edit that does NOT keep it at
// its own place, but is carried by a copy in another file, has NO landing at
// its own place and ONE landing in the copy.
#[test]
fn token_inside_outer_edit_lands_only_in_copy() {
    // File 0 (size 20):
    //   Outer edit [0, 15) -> literal "REPLACED" (8 bytes, drops inner edit!)
    //   Inner edit [4, 5) -> dependent "hh" (was "f", len 2)
    // File 1 (size 20):
    //   Edit [10, 11) -> copy(0, [2, 10)) (carries inner edit [4, 5) at offset 10 + (4 - 2) = 12..14)
    let set = make_set(
        vec![file(b"/s/a.h", 20, 1), file(b"/s/b.h", 20, 2)],
        vec![
            edit(0, 0, 15, vec![Piece::Literal(b"REPLACED".to_vec())]),
            edit(0, 4, 5, vec![Piece::Dependent { text: b"hh".to_vec(), was: b"f".to_vec() }]),
            edit(1, 10, 11, vec![Piece::Copy(Place { file: 0, lo: 2, hi: 10 })]),
        ],
    );
    let got = landings(&set).unwrap();
    // No landing in file 0; exactly one landing in file 1 at [12, 14).
    assert_eq!(
        got.dependent,
        vec![DependentLanding {
            file: 1,
            lo: 12,
            hi: 14,
            was: b"f".to_vec(),
            now: b"hh".to_vec(),
            edit: 1,
        }]
    );
}

// Mixed spelled, identifier (with and without key), literal and dependent pieces
// produce exact disjoint spelled and dependent landings in one pass.
#[test]
fn mixed_spelled_identifier_and_dependent_landings() {
    let k1: KeyId = d(0x11);
    let k2: KeyId = d(0x22);
    let set = make_set(
        vec![file(b"/s/a.cc", 20, 1)],
        vec![edit(
            0,
            2,
            10,
            vec![
                Piece::Spelled { key: k1, text: b"ns::g".to_vec() },
                Piece::Literal(b"(".to_vec()),
                Piece::Identifier { text: b"id_no_key".to_vec(), key: None },
                Piece::Literal(b", ".to_vec()),
                Piece::Identifier { text: b"id_key".to_vec(), key: Some(k2) },
                Piece::Literal(b", t.".to_vec()),
                Piece::Dependent { text: b"new_m".to_vec(), was: b"old_m".to_vec() },
                Piece::Literal(b")".to_vec()),
            ],
        )],
    );
    let got = landings(&set).unwrap();
    // Positions starting at 2:
    // "ns::g" -> [2, 7)
    // "(" -> [7, 8)
    // "id_no_key" -> [8, 17)
    // ", " -> [17, 19)
    // "id_key" -> [19, 25)
    // ", t." -> [25, 29)
    // "new_m" -> [29, 34)
    // ")" -> [34, 35)
    assert_eq!(
        got.spelled,
        vec![
            SpelledLanding { file: 0, lo: 2, hi: 7, key: k1 },
            SpelledLanding { file: 0, lo: 19, hi: 25, key: k2 },
        ]
    );
    assert_eq!(
        got.dependent,
        vec![DependentLanding {
            file: 0,
            lo: 29,
            hi: 34,
            was: b"old_m".to_vec(),
            now: b"new_m".to_vec(),
            edit: 0,
        }]
    );
}

// WP-653: this crate is optimised in dev and test builds. The two tests below
// fail when that build has no debug assertions or no overflow checks.
#[test]
#[should_panic(expected = "encoding invalid Designator")]
fn wp653_debug_assertions_are_on() {
    let unspelled = Designator {
        scope: vec![],
        name: Name::Identifier(b"f".to_vec()),
        spelling: vec![],
        how: DesignatorHow::Declared,
    };
    unspelled.encode(&mut Encoder::new());
}

#[test]
#[should_panic(expected = "attempt to add with overflow")]
fn wp653_overflow_checks_are_on() {
    let set = make_set(
        vec![file(b"/s/a.h", 40, 1)],
        vec![edit(0, 2, 5, vec![Piece::Literal(b"x".to_vec())])],
    );
    let _ = std::hint::black_box(layout(&set).unwrap().root(usize::MAX));
}
