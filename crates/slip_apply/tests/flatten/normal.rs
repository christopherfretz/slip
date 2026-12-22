//! Normal form, domain of composition and the L3 permission limit (§8.7).
use super::*;

#[test]
fn m4_materialized_destination_loses_only_permission() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"old bb cc\n")]);
    let first = make_set(
        1,
        vec![t0.file_ref(b"/a")],
        vec![make_edit(
            0,
            0,
            3,
            vec![Piece::Dependent { text: b"ren".to_vec(), was: b"old".to_vec() }],
        )],
        vec![],
    );
    let base = settle_to_flat(&first, 1, &t0).unwrap();
    for inline in [false, true] {
        // The copy of "ren bb" carries an insertion bound to bb only in
        // the second run. Both copies contain the same dependent token.
        let insert = make_insert(
            0,
            4,
            Side::Before,
            0,
            TokenRange { lo: 4, hi: 6 },
            vec![Piece::Literal(b"ns::".to_vec())],
        );
        let next = make_set(
            2,
            post_file_refs(&base, &t0).unwrap(),
            vec![make_edit(0, 7, 9, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 6 })])],
            if inline { vec![insert] } else { vec![] },
        );
        let flat = flatten(&base, &next, 2, &t0).unwrap();
        assert_i4(&base, &next, &flat, &t0).unwrap();
        let image = apply_map(&flat, &t0);
        let bytes = &image[b"/a".as_slice()];
        assert_eq!(bytes.windows(3).filter(|s| *s == b"ren").count(), 2);
        let tokens = dependent_landings(&flat).unwrap();
        let sites: Vec<_> = tokens
            .iter()
            .map(|t| {
                assert_eq!(t.was, b"old");
                assert_eq!(&bytes[t.lo as usize..t.hi as usize], b"ren");
                (t.lo, t.hi)
            })
            .collect();
        // A materialized destination loses its permission. This never
        // grants a different range permission or changes the source.
        assert_eq!(sites, if inline { vec![(0, 3)] } else { vec![(0, 3), (7, 10)] });
    }
}

#[test]
fn m4_flat_rejects_nested_edits() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"abcdef")]);
    let nested = vec![
        make_edit(0, 0, 5, vec![Piece::Copy(Place { file: 0, lo: 1, hi: 4 })]),
        make_edit(0, 2, 3, vec![Piece::Literal(b"C".to_vec())]),
    ];
    let raw = make_set(1, vec![t0.file_ref(b"/a")], nested.clone(), vec![]);
    raw.validate().unwrap();
    assert!(make_flat_set(1, vec![t0.file_ref(b"/a")], nested).validate().is_err());
}

#[test]
fn m4_flat_rejects_carrying_copies() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"abcdef")]);
    let copy = make_edit(0, 4, 5, vec![Piece::Copy(Place { file: 0, lo: 1, hi: 3 })]);
    for (lo, hi, ok) in [(1, 2, false), (1, 1, false), (3, 3, true), (3, 4, true)] {
        let set = make_flat_set(
            1,
            vec![t0.file_ref(b"/a")],
            vec![copy.clone(), make_edit(0, lo, hi, vec![Piece::Literal(b"X".to_vec())])],
        );
        assert_eq!(set.validate().is_ok(), ok, "{lo}..{hi}");
    }
}

#[test]
fn m4_flat_rejects_touching_deletions() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"abcdef")]);
    let rows = vec![make_edit(0, 1, 2, vec![]), make_edit(0, 2, 4, vec![])];
    let raw = make_set(1, vec![t0.file_ref(b"/a")], rows.clone(), vec![]);
    raw.validate().unwrap();
    assert!(make_flat_set(1, vec![t0.file_ref(b"/a")], rows).validate().is_err());
}

#[test]
fn m4_flat_cannot_be_a_next_pass() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"abcdef")]);
    let base = make_flat_set(1, vec![t0.file_ref(b"/a")], vec![make_edit(0, 1, 2, vec![])]);
    let next =
        make_flat_set(2, post_file_refs(&base, &t0).unwrap(), vec![make_edit(0, 2, 3, vec![])]);
    base.validate().unwrap();
    next.validate().unwrap();
    assert!(matches!(settle_to_flat(&base, 2, &t0), Err(slip_apply::ApplyError::Invalid(_))));
    assert!(matches!(flatten(&base, &next, 2, &t0), Err(slip_apply::ApplyError::Invalid(_))));
}

#[test]
fn m4_cancellation_takes_only_the_replacing_nodes() {
    // Adjacent deletions form one overlay span. Only the first one
    // replaces F's inserted bytes, so only its origin is cancelled.
    let t0 = MemFiles::from_pairs(&[(b"/a", b"abc")]);
    let base = make_flat_set(
        1,
        vec![t0.file_ref(b"/a")],
        vec![make_edit(0, 0, 0, vec![Piece::Literal(b"X".to_vec())])],
    );
    let next = make_set(
        2,
        post_file_refs(&base, &t0).unwrap(),
        vec![make_edit(0, 0, 1, vec![]), make_edit(0, 1, 2, vec![])],
        vec![],
    );
    let flat = flatten(&base, &next, 2, &t0).unwrap();
    assert_i4(&base, &next, &flat, &t0).unwrap();
    let records = flat.flat.unwrap();
    assert_eq!(records.cancelled.len(), 1);
    let cancelled: Vec<_> =
        records.cancelled[0].origins.iter().map(|o| (o.pass, o.lo, o.hi)).collect();
    assert_eq!(cancelled, [(1, 0, 0), (2, 0, 1)]);
}

#[test]
fn m4_an_empty_step_does_not_legalize_a_malformed_pass() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"abc")]);
    let base = make_flat_set(1, vec![t0.file_ref(b"/a")], vec![make_edit(0, 0, 1, vec![])]);
    let mut empty = make_set(2, vec![], vec![], vec![]);
    assert!(empty.validate().is_err());
    let composed = flatten(&base, &empty, 2, &t0).unwrap();
    assert_eq!(composed.edits, base.edits);
    assert_eq!(composed.flat, base.flat);
    let mut with_metadata = empty.clone();
    with_metadata.counters.push(slip_model::Counter { name: "counter".into(), value: 1 });
    assert!(flatten(&base, &with_metadata, 2, &t0).is_err());
    empty.files.push(t0.file_ref(b"/a"));
    assert!(matches!(flatten(&base, &empty, 2, &t0), Err(slip_apply::ApplyError::Invalid(_))));
}

#[test]
fn m4_changed_point_inside_a_live_edit_has_no_force() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"abc")]);
    let edit = make_edit(0, 0, 3, vec![Piece::Literal(b"xyz".to_vec())]);
    let mut flat = make_flat_set(1, vec![t0.file_ref(b"/a")], vec![edit]);
    flat.changed.push(slip_model::editset::Exempt {
        key: d(5),
        place: Place { file: 0, lo: 1, hi: 1 },
        reason: b"projected".to_vec(),
        in_force: false,
        observers: 1,
        first: vec![d(1)],
    });
    flat.validate().unwrap();
    assert_eq!(EditSet::from_bytes(&flat.to_bytes()).unwrap(), flat);
    flat.changed[0].in_force = true;
    assert!(flat.validate().is_err());
    flat.changed[0].in_force = false;
    flat.flat = None;
    assert!(flat.validate().is_err());
}

#[test]
fn m4_empty_insertion_can_carry_a_nested_copy() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"abcd"), (b"/b", b"xy"), (b"/c", b"z")]);
    let raw = make_set(
        1,
        t0.0.keys().map(|p| t0.file_ref(p)).collect(),
        vec![
            make_edit(0, 0, 2, vec![Piece::Copy(Place { file: 1, lo: 0, hi: 2 })]),
            make_edit(0, 2, 4, vec![]),
            make_edit(1, 0, 1, vec![]),
            make_edit(1, 1, 2, vec![]),
            make_edit(2, 0, 1, vec![]),
        ],
        vec![make_insert(
            2,
            0,
            Side::Before,
            0,
            TokenRange { lo: 0, hi: 1 },
            vec![Piece::Copy(Place { file: 0, lo: 0, hi: 4 })],
        )],
    );
    let flat = settle_to_flat(&raw, 1, &t0).unwrap();
    assert_i4(&EditSet::original_image(raw.plan, raw.transform), &raw, &flat, &t0).unwrap();
    assert_eq!(flat.insertion_count(), 0);
    let section = flat.flat.unwrap();
    assert_eq!(section.cancelled.len(), 1);
    assert_eq!(section.cancelled[0].origins.len(), 5);
}

#[test]
fn m4_copy_equal_to_an_edit_is_not_emptied_by_it() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"abcd"), (b"/b", b"z")]);
    let base = make_flat_set(1, vec![t0.file_ref(b"/a")], vec![make_edit(0, 1, 3, vec![])]);
    let mut refs = post_file_refs(&base, &t0).unwrap();
    refs.push(t0.file_ref(b"/b"));
    let raw = make_set(
        2,
        refs,
        vec![make_edit(0, 0, 2, vec![]), make_edit(1, 0, 1, vec![])],
        vec![make_insert(
            1,
            0,
            Side::Before,
            0,
            TokenRange { lo: 0, hi: 1 },
            vec![Piece::Copy(Place { file: 0, lo: 0, hi: 2 })],
        )],
    );
    let flat = flatten(&base, &raw, 2, &t0).unwrap();
    assert_i4(&base, &raw, &flat, &t0).unwrap();
    assert_eq!(flat.insertion_count(), 1);
    assert!(flat.flat.as_ref().unwrap().cancelled.is_empty());
    assert!(apply_map(&flat, &t0)[b"/b".as_slice()].windows(2).any(|s| s == b"ad"));
}

#[test]
fn m4_empty_copy_whose_source_is_also_cancelled() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"m"), (b"/b", b"z")]);
    let base = make_flat_set(
        1,
        vec![t0.file_ref(b"/a")],
        vec![make_edit(0, 0, 0, vec![Piece::Literal(b"xy".to_vec())])],
    );
    let mut refs = post_file_refs(&base, &t0).unwrap();
    refs.push(t0.file_ref(b"/b"));
    let raw = make_set(
        2,
        refs,
        vec![make_edit(0, 0, 1, vec![]), make_edit(0, 1, 2, vec![]), make_edit(1, 0, 1, vec![])],
        vec![make_insert(
            1,
            0,
            Side::Before,
            0,
            TokenRange { lo: 0, hi: 1 },
            vec![Piece::Copy(Place { file: 0, lo: 0, hi: 2 })],
        )],
    );
    let flat = flatten(&base, &raw, 2, &t0).unwrap();
    assert_i4(&base, &raw, &flat, &t0).unwrap();
    assert_eq!(flat.insertion_count(), 0);
    let history = &flat.flat.as_ref().unwrap().cancelled;
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].origins[0].pass, 1);
    assert!(history[1].origins.iter().all(|o| o.pass == 2));
    assert!(
        history[1]
            .origins
            .iter()
            .filter(|o| o.insertion.is_none())
            .all(|o| history[0].origins.contains(o))
    );
}

#[test]
fn cancelled_insert_is_the_only_destination_of_nested_deletions() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"abc"), (b"/b", b"z")]);
    let raw = make_set(
        1,
        vec![t0.file_ref(b"/a"), t0.file_ref(b"/b")],
        vec![
            make_edit(0, 0, 1, vec![]),
            make_edit(0, 0, 3, vec![Piece::Literal(b"q".to_vec())]),
            make_edit(0, 1, 2, vec![]),
            make_edit(1, 0, 1, vec![]),
        ],
        vec![make_insert(
            1,
            0,
            Side::Before,
            0,
            TokenRange { lo: 0, hi: 1 },
            vec![Piece::Copy(Place { file: 0, lo: 0, hi: 2 })],
        )],
    );
    raw.validate().unwrap();
    let image = apply_map(&raw, &t0);
    assert_eq!(image[b"/a".as_slice()], b"q");
    assert_eq!(image[b"/b".as_slice()], b"");
    let flat = settle_to_flat(&raw, 1, &t0).unwrap();
    let section = flat.flat.as_ref().unwrap();
    assert_eq!(section.cancelled.len(), 1);
    assert_eq!(
        section.cancelled[0].origins.iter().map(|o| (o.file, o.lo, o.hi)).collect::<Vec<_>>(),
        [(0, 0, 1), (0, 1, 2), (1, 0, 0)]
    );
    assert_eq!(section.provenance[0].origins.len(), 1);
    assert_i4(&EditSet::original_image(raw.plan, raw.transform), &raw, &flat, &t0).unwrap();
}
