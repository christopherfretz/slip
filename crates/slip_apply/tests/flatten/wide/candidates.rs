//! Small witnesses for the record laws. Always check the bytes before
//! comparing representations, so a failed I4 is reported separately.
use super::*;
use slip_apply::flatten::flatten_materialized;

fn copied_writer(piece: Piece) -> (EditSet, EditSet) {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"a b")]);
    let mut writer = make_edit(0, 0, 1, vec![piece]);
    writer.observers = 2;
    writer.votes = 3;
    writer.first = vec![d(21), d(22)];
    let source = make_set(1, vec![t0.file_ref(b"/a")], vec![writer], vec![]);
    let one = settle_to_flat(&source, 1, &t0).unwrap();
    let t1 = MemFiles(image(&one, &t0));
    let two = make_set(
        2,
        vec![t1.file_ref(b"/a")],
        vec![make_edit(0, 2, 3, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 1 })])],
        vec![],
    );
    let flat = flatten(&one, &two, 2, &t0).unwrap();
    let written = flatten_materialized(&one, &two, 2, &t0).unwrap();
    for set in [&flat, &written] {
        assert_eq!(image(set, &t0), image(&two, &t1), "I4");
    }
    (flat, written)
}

#[test]
fn copied_writer_contributes_counts_and_first_observers() {
    let (flat, written) = copied_writer(Piece::Literal(b"z".to_vec()));
    for set in [flat, written] {
        let e = &set.edits[1];
        assert_eq!((e.observers, e.votes), (2, 3));
        assert_eq!(e.first, [d(0x11), d(21)]);
    }
}

fn tagged_writer(piece: &Piece) {
    let (flat, written) = copied_writer(piece.clone());
    for set in [flat, written] {
        assert_eq!(set.edits[1].pieces, std::slice::from_ref(piece));
    }
}

#[test]
fn copied_spelled_writer_keeps_its_landing() {
    tagged_writer(&Piece::Spelled { key: d(1), text: b"z".to_vec() });
}

#[test]
fn copied_identifier_writer_keeps_its_tag() {
    tagged_writer(&Piece::Identifier { key: Some(d(2)), text: b"z".to_vec() });
}

#[test]
fn copied_dependent_writer_keeps_its_landing() {
    tagged_writer(&Piece::Dependent { was: b"a".to_vec(), text: b"z".to_vec() });
}

#[test]
fn touching_deletions_are_one_overlay_row() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"abc")]);
    for across in [false, true] {
        let mut edits = vec![make_edit(0, 0, 1, vec![])];
        if !across {
            edits.push(make_edit(0, 1, 2, vec![]));
        }
        let first = make_set(1, vec![t0.file_ref(b"/a")], edits, vec![]);
        let mut flat = settle_to_flat(&first, 1, &t0).unwrap();
        if across {
            let second = make_set(
                2,
                post_file_refs(&flat, &t0).unwrap(),
                vec![make_edit(0, 0, 1, vec![])],
                vec![],
            );
            flat = flatten(&flat, &second, 2, &t0).unwrap();
        }
        assert_eq!(image(&flat, &t0)[b"/a".as_slice()], b"c");
        assert_eq!(flat.edits.len(), 1);
        assert_eq!(flat.flat.unwrap().provenance[0].origins.len(), 2);
    }
}

#[test]
fn settling_a_carried_edit_matches_empty_base_composition() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"abc z")]);
    let set = make_set(
        1,
        vec![t0.file_ref(b"/a")],
        vec![
            make_edit(0, 0, 3, vec![]),
            make_edit(0, 1, 2, vec![Piece::Literal(b"Q".to_vec())]),
            make_edit(0, 4, 5, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 3 })]),
        ],
        vec![],
    );
    let a = settle_to_flat(&set, 1, &t0).unwrap();
    let b = flatten(&empty_base(), &set, 1, &t0).unwrap();
    assert_eq!(image(&a, &t0), image(&set, &t0));
    assert_eq!(image(&b, &t0), image(&set, &t0));
    assert_eq!(a, b);
}

#[test]
fn erasing_insertion_with_neighbour_cancels_only_the_insertion() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"a b")]);
    let first = make_set(
        1,
        vec![t0.file_ref(b"/a")],
        vec![],
        vec![make_insert(
            0,
            0,
            Side::Before,
            0,
            TokenRange { lo: 0, hi: 1 },
            vec![Piece::Literal(b"x;".to_vec())],
        )],
    );
    let one = settle_to_flat(&first, 1, &t0).unwrap();
    let t1 = MemFiles(image(&one, &t0));
    let hi = t1.0[b"/a".as_slice()].len() as u64 - 2;
    let second = make_set(2, vec![t1.file_ref(b"/a")], vec![make_edit(0, 0, hi, vec![])], vec![]);
    let flat = flatten(&one, &second, 2, &t0).unwrap();
    assert_eq!(image(&flat, &t0), image(&second, &t1));
    assert_eq!(flat.insertion_count(), 0);
    let section = flat.flat.unwrap();
    assert_eq!(section.cancelled.len(), 1);
    assert_eq!(section.cancelled[0].origins.len(), 2);
    assert!(section.provenance[0].origins.iter().all(|o| o.insertion.is_none()));
}

#[test]
fn deleted_writer_attribution_is_path_independent() {
    let t0 = MemFiles::from_pairs(&[
        (b"/s/a.cc", b"aa bb cc\n"),
        (b"/s/b.cc", b"zz\n"),
        (b"/s/c.cc", b"yy\n"),
    ]);
    let mut del = make_edit(0, 3, 6, vec![]);
    del.subjects = vec![d(0x55)];
    let first = make_set(1, vec![t0.file_ref(b"/s/a.cc")], vec![del], vec![]);
    let one = settle_to_flat(&first, 1, &t0).unwrap();
    let t1 = MemFiles(image(&one, &t0));
    let ins = make_insert(
        2,
        0,
        Side::Before,
        0,
        TokenRange { lo: 0, hi: 2 },
        vec![Piece::Literal(b"int ".to_vec())],
    );
    for (lo, hi, inside) in [(0, 5, true), (0, 3, false), (3, 5, false)] {
        for inserts in [vec![], vec![ins.clone()]] {
            let mut dest = make_edit(1, 0, 2, vec![Piece::Copy(Place { file: 0, lo, hi })]);
            dest.subjects = vec![d(0x77)];
            let second =
                make_set(2, t1.0.keys().map(|p| t1.file_ref(p)).collect(), vec![dest], inserts);
            let flat = flatten(&one, &second, 2, &t0).unwrap();
            assert_eq!(image(&flat, &t0), image(&second, &t1));
            let b = flat.file_index(b"/s/b.cc").unwrap();
            let i = flat.edits.iter().position(|e| e.file == b).unwrap();
            let row = &flat.flat.as_ref().unwrap().provenance[i];
            let origins: Vec<_> = row.origins.iter().map(|o| (o.pass, o.lo, o.hi)).collect();
            assert_eq!(origins, if inside { vec![(1, 3, 6), (2, 0, 2)] } else { vec![(2, 0, 2)] });
            assert_eq!(row.subjects, if inside { vec![d(0x55), d(0x77)] } else { vec![d(0x77)] });
            assert_eq!(flat.edits[i].subjects, row.subjects);
        }
    }
}

#[test]
fn empty_insert_expansion_does_not_lose_an_origin() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"xy"), (b"/b", b"z")]);
    let pass = make_set(
        1,
        vec![t0.file_ref(b"/a"), t0.file_ref(b"/b")],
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
    pass.validate().unwrap();
    let expected = image(&pass, &t0);
    let flat = settle_to_flat(&pass, 1, &t0).unwrap();
    assert_eq!(image(&flat, &t0), expected);
    assert_eq!(flat.insertion_count(), 0);
    let section = flat.flat.as_ref().unwrap();
    assert_eq!(section.cancelled.len(), 1);
    let row = &section.cancelled[0];
    assert_eq!(
        row.origins.iter().map(|o| (o.file, o.lo, o.hi, o.insertion.is_some())).collect::<Vec<_>>(),
        [(0, 0, 1, false), (0, 1, 2, false), (1, 0, 0, true)]
    );
    assert_eq!(EditSet::from_bytes(&flat.to_bytes()).unwrap(), flat);
    for insertion_only in [false, true] {
        let mut invalid = flat.clone();
        invalid.flat.as_mut().unwrap().cancelled[0]
            .origins
            .retain(|o| o.insertion.is_some() == insertion_only);
        assert!(invalid.validate().is_err());
    }
    let mut missing = flat.clone();
    missing.flat.as_mut().unwrap().provenance[0].origins.remove(0);
    assert!(missing.validate().is_err());
    let mut incomplete = flat.clone();
    incomplete.flat.as_mut().unwrap().cancelled[0].origins.remove(0);
    assert!(incomplete.validate().is_err());
    let mut forged = flat.clone();
    forged.flat.as_mut().unwrap().cancelled[0].origins[0].rung = 12;
    assert!(forged.validate().is_err());
}

// The copy of "aa" carries an insertion whose own copy reads a third
// file. Losing that last edge leaves the inserted text but drops its writer.
#[test]
fn carried_insertion_inherits_the_writers_of_its_own_copy() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"aa"), (b"/b", b"bb"), (b"/c", b"cc")]);
    let prior = make_set(
        1,
        vec![t0.file_ref(b"/c")],
        vec![make_edit(0, 0, 2, vec![Piece::Literal(b"X".to_vec())])],
        vec![],
    );
    let base = settle_to_flat(&prior, 1, &t0).unwrap();
    let t1 = MemFiles(image(&base, &t0));
    let pass = make_set(
        2,
        t1.0.keys().map(|p| t1.file_ref(p)).collect(),
        vec![make_edit(1, 0, 2, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 2 })])],
        vec![make_insert(
            0,
            0,
            Side::Before,
            0,
            TokenRange { lo: 0, hi: 2 },
            vec![Piece::Copy(Place { file: 2, lo: 0, hi: 1 })],
        )],
    );
    let flat = flatten(&base, &pass, 2, &t0).unwrap();
    let output = image(&flat, &t0);
    assert_eq!(output, image(&pass, &t1), "I4");
    assert_eq!(output[b"/b".as_slice()], b"X aa");
    let b = flat.file_index(b"/b").unwrap();
    let i = flat.edits.iter().position(|e| e.file == b).unwrap();
    let origins = &flat.flat.as_ref().unwrap().provenance[i].origins;
    assert!(origins.iter().any(|o| o.pass == 2 && o.insertion.is_some()));
    assert!(origins.iter().any(|o| o.pass == 1 && flat.files[o.file as usize].path == b"/c"));
}

// Adding a write to the left deletion splits one normalized row. The
// right deletion is still present, with only its own original writer.
#[test]
fn extra_insertion_splits_the_edd_deletion_without_losing_a_member() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"edd")]);
    let first = make_set(1, vec![t0.file_ref(b"/a")], vec![make_edit(0, 2, 3, vec![])], vec![]);
    let base = settle_to_flat(&first, 1, &t0).unwrap();
    let t1 = MemFiles(image(&base, &t0));
    let mut next = make_set(2, vec![t1.file_ref(b"/a")], vec![make_edit(0, 0, 2, vec![])], vec![]);
    let old = flatten(&base, &next, 2, &t0).unwrap();
    assert_i4(&base, &next, &old, &t0).unwrap();
    assert_eq!(old.edits.len(), 1);
    assert_eq!((old.edits[0].lo, old.edits[0].hi), (0, 3));
    let extra = make_insert(
        0,
        0,
        Side::Before,
        99,
        TokenRange { lo: 0, hi: 2 },
        vec![Piece::Literal(b"X".to_vec())],
    );
    let x = EditProvenance::from_insert_edit(2, 0, &extra, true).origins[0];
    next.insertions.edits.push(extra);
    let split = flatten(&base, &next, 2, &t0).unwrap();
    assert_i4(&base, &next, &split, &t0).unwrap();
    assert_eq!(split.edits.iter().map(|e| (e.lo, e.hi)).collect::<Vec<_>>(), [(0, 2), (2, 3)]);
    labels::check(&base, &next, &split, &t1).unwrap();
    let rows = &split.flat.as_ref().unwrap().provenance;
    assert_eq!(rows[0].origins.len(), 2);
    assert!(rows[0].origins.iter().all(|o| o.pass == 2));
    assert_eq!(rows[1].origins, base.flat.as_ref().unwrap().provenance[0].origins);
    let mut counts = laws::Comparisons::default();
    laws::compare_extra(&old, split, x, &t0, &mut counts).unwrap();
    assert_eq!((counts.untouched, counts.touched_a, counts.touched_b), (0, 1, 2));
}

// A second neighbour shares a boundary with the first. A separate row
// beyond a one-byte gap must still match, field for field, both ways.
#[test]
fn affected_component_follows_consecutive_sites_and_stops_at_a_gap() {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"abc d")]);
    let change = |lo| make_edit(0, lo, lo + 1, vec![Piece::Literal(b"q".to_vec())]);
    let mut pass =
        make_set(1, vec![t0.file_ref(b"/a")], vec![change(0), change(1), change(4)], vec![]);
    let before = settle_to_flat(&pass, 1, &t0).unwrap();
    let extra = change(2);
    let x = EditProvenance::from_edit(1, 0, &extra).origins[0];
    pass.edits.insert(2, extra);
    let after = settle_to_flat(&pass, 1, &t0).unwrap();
    assert_eq!(image(&after, &t0), image(&pass, &t0));
    labels::check(&empty_base(), &pass, &after, &t0).unwrap();
    let mut counts = laws::Comparisons::default();
    laws::compare_extra(&before, after, x, &t0, &mut counts).unwrap();
    assert_eq!((counts.untouched, counts.touched_a, counts.touched_b), (2, 2, 3));
}
