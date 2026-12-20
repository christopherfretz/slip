//! WP-464. Every pass may copy any input file, move nested edits to
//! multiple destinations, or edit a source used by an earlier copy.
use super::*;

fn image(set: &EditSet, base: &MemFiles) -> BTreeMap<Vec<u8>, Vec<u8>> {
    let mut map = base.0.clone();
    if set.is_flat() && !set.has_edits() {
        return map;
    }
    for (p, b) in apply_map(set, base) {
        map.insert(p, b);
    }
    map
}

#[test]
fn m4_insertion_count_carried_insertion() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"aa bb cc\n")]);
    let refs = vec![t0.file_ref(b"/s/a.cc")];
    let es1 = make_set(
        1,
        refs,
        vec![make_edit(0, 6, 8, vec![Piece::Copy(Place { file: 0, lo: 3, hi: 5 })])],
        vec![make_insert(
            0,
            3,
            Side::Before,
            0,
            TokenRange { lo: 3, hi: 5 },
            vec![Piece::Literal(b"ns::".to_vec())],
        )],
    );
    es1.validate().unwrap();
    let seq = apply_map(&es1, &t0);
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let flat = apply_map(&f1, &t0);
    assert_eq!(seq, flat);
    assert_eq!(es1.insertion_count(), f1.insertion_count(), "settling changes the insertion count");
}

#[test]
fn m4_es_copy_starting_at_pass1_insertion() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"aa bb cc\n")]);
    let refs = vec![t0.file_ref(b"/s/a.cc")];
    let es1 = make_set(
        1,
        refs,
        vec![],
        vec![make_insert(
            0,
            3,
            Side::Before,
            0,
            TokenRange { lo: 3, hi: 5 },
            vec![Piece::Literal(b"ns::".to_vec())],
        )],
    );
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let t1 = image(&f1, &t0);
    let t1m = MemFiles(t1);
    // T1 = "aa ns:: bb cc\n": replace "cc" (11..13) by a copy of "ns:: bb" (3..10).
    let es2 = make_set(
        2,
        vec![t1m.file_ref(b"/s/a.cc")],
        vec![make_edit(0, 11, 13, vec![Piece::Copy(Place { file: 0, lo: 3, hi: 10 })])],
        vec![],
    );
    let seq = image(&es2, &t1m);
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    let flat = image(&f2, &t0);
    assert_eq!(flat[b"/s/a.cc".as_slice()], b"aa ns:: bb ns:: bb\n");
    assert_eq!(seq, flat, "I4: flatten differs from sequential apply");
}

#[test]
fn m4_settle_after_insertion_at_copy_lo() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"aa bb cc\n")]);
    let refs = vec![t0.file_ref(b"/s/a.cc")];
    let es1 = make_set(
        1,
        refs,
        vec![make_edit(0, 6, 8, vec![Piece::Copy(Place { file: 0, lo: 2, hi: 5 })])],
        vec![make_insert(
            0,
            2,
            Side::After,
            0,
            TokenRange { lo: 0, hi: 2 },
            vec![Piece::Literal(b"::x".to_vec())],
        )],
    );
    es1.validate().unwrap();
    let seq = image(&es1, &t0);
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let flat = image(&f1, &t0);
    assert_eq!(flat[b"/s/a.cc".as_slice()], b"aa ::x bb  bb\n");
    assert_eq!(seq, flat, "settle_to_flat differs from apply of the same one-pass set");
}

#[test]
fn m4_pass2_source_edit_does_not_leak_into_nested_pass1_copy() {
    let t0 = MemFiles::from_pairs(&[
        (b"/s/a.cc", b"01234567\n"),
        (b"/s/b.cc", b"bbbb\n"),
        (b"/s/c.cc", b"C\n"),
    ]);
    let paths: Vec<Vec<u8>> = vec![b"/s/a.cc".to_vec(), b"/s/b.cc".to_vec(), b"/s/c.cc".to_vec()];
    let refs: Vec<FileRef> = paths.iter().map(|p| t0.file_ref(p)).collect();
    let es1 = make_set(
        1,
        refs,
        vec![
            make_edit(0, 0, 8, vec![]),
            make_edit(0, 2, 3, vec![Piece::Copy(Place { file: 1, lo: 0, hi: 3 })]),
            make_edit(2, 0, 1, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 8 })]),
        ],
        vec![],
    );
    es1.validate().unwrap();
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let t1 = image(&f1, &t0);
    let t1m = MemFiles(t1);
    let es2 = make_set(
        2,
        vec![t1m.file_ref(b"/s/b.cc")],
        vec![make_edit(0, 1, 2, vec![Piece::Literal(b"Q".to_vec())])],
        vec![],
    );
    let seq = image(&es2, &t1m);
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    let flat = image(&f2, &t0);
    assert_eq!(flat[b"/s/c.cc".as_slice()], b"01bbb34567\n");
    assert_eq!(seq, flat, "I4: a pass-2 edit leaked into a pass-1 copy");
}

fn has_origin(f: &EditSet, pass: u64, lo: u64, hi: u64) -> bool {
    f.flat
        .as_ref()
        .unwrap()
        .provenance
        .iter()
        .flat_map(|p| &p.origins)
        .any(|o| o.pass == pass && o.lo == lo && o.hi == hi && o.insertion.is_none())
}

#[test]
fn m4_overwriting_a_move_keeps_nested_and_root_provenance() {
    for with_insert in [true, false] {
        let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"0123 tail\n"), (b"/s/c.cc", b"C rest\n")]);
        let paths: Vec<Vec<u8>> = vec![b"/s/a.cc".to_vec(), b"/s/c.cc".to_vec()];
        let refs: Vec<FileRef> = paths.iter().map(|p| t0.file_ref(p)).collect();
        let ins = if with_insert {
            vec![make_insert(
                1,
                2,
                Side::Before,
                0,
                TokenRange { lo: 2, hi: 6 },
                vec![Piece::Literal(b"k".to_vec())],
            )]
        } else {
            vec![]
        };
        let es1 = make_set(
            1,
            refs,
            vec![
                make_edit(0, 0, 4, vec![]),
                make_edit(0, 1, 2, vec![Piece::Literal(b"N".to_vec())]),
                make_edit(1, 0, 1, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 4 })]),
            ],
            ins,
        );
        es1.validate().unwrap();
        let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
        let t1 = image(&f1, &t0);
        let t1m = MemFiles(t1);
        // T1 c = "0N23 rest\n" (or with "k" inserted): replace the moved "0N23" by "Z".
        let es2 = make_set(
            2,
            vec![t1m.file_ref(b"/s/c.cc")],
            vec![make_edit(0, 0, 4, vec![Piece::Literal(b"Z".to_vec())])],
            vec![],
        );
        let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
        assert_eq!(image(&f2, &t0), image(&es2, &t1m));
        let root = has_origin(&f2, 1, 0, 1);
        let nested = has_origin(&f2, 1, 1, 2);
        assert!(root, "lost overwritten destination");
        assert!(nested, "with_insert={with_insert}: nested pass-1 edit's provenance lost in F(2)");
    }
}

fn rand_copy(rng: &mut Rng, files: &[FileRef]) -> Option<Piece> {
    let nz: Vec<usize> = (0..files.len()).filter(|&i| files[i].size >= 1).collect();
    if nz.is_empty() {
        return None;
    }
    let f = nz[rng.range(nz.len())];
    let sz = files[f].size;
    let a = rng.range(sz as usize) as u64;
    let b = a + 1 + rng.range(((sz - a) as usize).min(8)) as u64;
    Some(Piece::Copy(Place { file: f as u64, lo: a, hi: b.min(sz) }))
}

fn wide_pieces(rng: &mut Rng, files: &[FileRef], allow_dep: bool) -> Vec<Piece> {
    let count = rng.range(4);
    let mut pieces = Vec::new();
    for _ in 0..count {
        match rng.range(7) {
            0 | 1 => push_coalesced(&mut pieces, Piece::Literal(rand_ident(rng, 5))),
            2 => push_coalesced(
                &mut pieces,
                Piece::Spelled { key: d((rng.range(5) + 1) as u8), text: rand_ident(rng, 4) },
            ),
            3 if allow_dep => push_coalesced(
                &mut pieces,
                Piece::Dependent { text: rand_ident(rng, 4), was: b"was".to_vec() },
            ),
            _ => {
                if let Some(c) = rand_copy(rng, files) {
                    push_coalesced(&mut pieces, c);
                }
            }
        }
    }
    pieces
}

fn gen_wide(
    rng: &mut Rng,
    round: u64,
    files: &[FileRef],
    file_bytes: &[Vec<u8>],
    with_inserts: bool,
) -> EditSet {
    let mut edits: Vec<Edit> = Vec::new();
    let mut inserts = Vec::new();
    let allow_dep = !with_inserts;
    let mut outers: Vec<(u64, u64, u64)> = Vec::new();
    for (fi, f) in files.iter().enumerate() {
        let sz = f.size;
        if sz == 0 {
            continue;
        }
        let mut cursor = 0u64;
        let mut tops: Vec<(u64, u64)> = Vec::new();
        for _ in 0..=rng.range(4) {
            if cursor >= sz {
                break;
            }
            let lo = cursor + rng.range(((sz - cursor) as usize).min(5)) as u64;
            if lo >= sz {
                break;
            }
            let hi = (lo + 1 + rng.range(((sz - lo) as usize).min(8)) as u64).min(sz);
            edits.push(make_edit(fi as u64, lo, hi, wide_pieces(rng, files, allow_dep)));
            tops.push((lo, hi));
            cursor = if rng.range(2) == 0 { hi } else { hi + 1 };
        }
        // Nested edits strictly inside a top edit (only visible where a copy carries them).
        for &(lo, hi) in &tops {
            if hi - lo >= 3 && rng.range(2) == 0 {
                let a = lo + 1 + rng.range((hi - lo - 2) as usize) as u64;
                let b = a + 1 + rng.range((hi - a - 1).max(1) as usize) as u64;
                if b <= hi && (a, b) != (lo, hi) {
                    edits.push(make_edit(fi as u64, a, b, wide_pieces(rng, files, allow_dep)));
                    outers.push((fi as u64, lo, hi));
                }
            }
        }
        if with_inserts {
            let tokens = ident_tokens(&file_bytes[fi]);
            for _ in 0..rng.range(3) {
                if tokens.is_empty() {
                    break;
                }
                let tok = tokens[rng.range(tokens.len())];
                let side = if rng.range(2) == 0 { Side::Before } else { Side::After };
                let at = if side == Side::Before { tok.lo } else { tok.hi };
                if tops.iter().any(|&(lo, hi)| (lo < at && at < hi) || (lo < tok.hi && tok.lo < hi))
                {
                    continue;
                }
                let mut t = rand_ident(rng, 4);
                t.push(b';');
                let rank = inserts.len() as u32;
                inserts.push(make_insert(fi as u64, at, side, rank, tok, vec![Piece::Literal(t)]));
            }
        }
    }
    // Move: copy each outer range (with its nested edit) into an edit elsewhere,
    // sometimes into two destinations.
    for &(of, lo, hi) in &outers {
        for _ in 0..=rng.range(2) {
            let cands: Vec<usize> = (0..edits.len()).filter(|&i| edits[i].file != of).collect();
            if cands.is_empty() || rng.range(4) == 0 {
                continue;
            }
            let i = cands[rng.range(cands.len())];
            let at = rng.range(edits[i].pieces.len() + 1);
            edits[i].pieces.insert(at, Piece::Copy(Place { file: of, lo, hi }));
        }
    }
    for (index, edit) in edits.iter_mut().enumerate() {
        edit.subjects = vec![d((round as u8) * 40 + index as u8)];
    }
    make_set(round, files.to_vec(), edits, inserts)
}

fn usable(set: &EditSet, files: &MemFiles) -> bool {
    set.validate().is_ok()
        && slip_model::landings::layout(set).is_ok()
        && build_flat(set, files).is_ok()
}

/// An ordinary Before at the high end is outside. An After at the high
/// end is inside when its complete token lies inside the copy.
#[test]
fn m4_copy_hi_uses_the_bound_token() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"aa bb cc\n")]);
    for (side, token, expected) in [
        (Side::After, TokenRange { lo: 3, hi: 5 }, true),
        (Side::Before, TokenRange { lo: 6, hi: 8 }, false),
    ] {
        let at = if side == Side::Before { token.lo } else { token.hi };
        let set = make_set(
            1,
            vec![t0.file_ref(b"/s/a.cc")],
            vec![make_edit(0, 0, 2, vec![Piece::Copy(Place { file: 0, lo: 3, hi: at })])],
            vec![make_insert(0, at, side, 0, token, vec![Piece::Literal(b"X".to_vec())])],
        );
        let flat = settle_to_flat(&set, 1, &t0).unwrap();
        let result = image(&flat, &t0);
        assert_eq!(result, image(&set, &t0));
        assert_eq!(
            std::str::from_utf8(&result[b"/s/a.cc".as_slice()]).unwrap().matches('X').count(),
            if expected { 2 } else { 1 }
        );
    }
}

#[test]
fn m4_insertion_before_replace_keeps_both_origins() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"aa bb\n")]);
    let set = make_set(
        1,
        vec![t0.file_ref(b"/s/a.cc")],
        vec![make_edit(0, 2, 5, vec![Piece::Literal(b" Q".to_vec())])],
        vec![make_insert(
            0,
            2,
            Side::After,
            0,
            TokenRange { lo: 0, hi: 2 },
            vec![Piece::Literal(b"X".to_vec())],
        )],
    );
    let flat = settle_to_flat(&set, 1, &t0).unwrap();
    assert_eq!(image(&flat, &t0), image(&set, &t0));
    assert_eq!(flat.edits.len(), 1);
    assert_eq!(flat.flat.unwrap().provenance[0].origins.len(), 2);
}

#[test]
fn m4_copy_of_pass1_text_keeps_writer_provenance() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"aa bb cc\n")]);
    let mut e1 = make_edit(0, 3, 5, vec![Piece::Literal(b"NN".to_vec())]);
    e1.subjects = vec![d(0x55)];
    let es1 = make_set(1, vec![t0.file_ref(b"/s/a.cc")], vec![e1], vec![]);
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let t1 = MemFiles(image(&f1, &t0));
    assert_eq!(t1.0[b"/s/a.cc".as_slice()], b"aa NN cc\n");
    // With an unrelated insertion, settlement materializes the copy.
    // Without it, composition slices the writer directly.
    let insert = make_insert(
        0,
        0,
        Side::Before,
        0,
        TokenRange { lo: 0, hi: 2 },
        vec![Piece::Literal(b"int ".to_vec())],
    );
    for inserts in [vec![], vec![insert]] {
        let es2 = make_set(
            2,
            vec![t1.file_ref(b"/s/a.cc")],
            vec![make_edit(0, 6, 8, vec![Piece::Copy(Place { file: 0, lo: 3, hi: 5 })])],
            inserts,
        );
        let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
        assert_eq!(image(&f2, &t0), image(&es2, &t1));
        let i = f2.edits.iter().position(|e| e.lo == 6 && e.hi == 8).expect("destination edit");
        let prov = &f2.flat.as_ref().unwrap().provenance[i];
        assert!(prov.origins.iter().any(|o| o.pass == 2 && o.lo == 6 && o.hi == 8));
        assert!(
            prov.origins.iter().any(|o| o.pass == 1 && o.lo == 3 && o.hi == 5),
            "writer origin missing"
        );
        assert!(prov.subjects.contains(&d(0x55)), "writer subject missing");
        assert!(f2.edits[i].subjects.contains(&d(0x55)), "edit subjects miss the writer");
    }
}

#[test]
fn m4_carried_overwrite_does_not_name_the_replaced_writer() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"aa bb cc dd\n"), (b"/s/b.cc", b"zz\n")]);
    let mut e1 = make_edit(0, 3, 5, vec![Piece::Literal(b"NN".to_vec())]);
    e1.subjects = vec![d(0x55)];
    let es1 = make_set(1, vec![t0.file_ref(b"/s/a.cc")], vec![e1], vec![]);
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let t1 = MemFiles(image(&f1, &t0));
    assert_eq!(t1.0[b"/s/a.cc".as_slice()], b"aa NN cc dd\n");
    let insert = make_insert(
        1,
        0,
        Side::Before,
        0,
        TokenRange { lo: 0, hi: 2 },
        vec![Piece::Literal(b"int ".to_vec())],
    );
    // Exercise slicing and the path where settlement materializes every copy.
    for inserts in [vec![], vec![insert]] {
        let mut nested = make_edit(0, 3, 5, vec![Piece::Literal(b"QQ".to_vec())]);
        nested.subjects = vec![d(0x66)];
        let mut dest = make_edit(0, 9, 11, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 8 })]);
        dest.subjects = vec![d(0x77)];
        let es2 = make_set(
            2,
            vec![t1.file_ref(b"/s/a.cc"), t1.file_ref(b"/s/b.cc")],
            vec![nested, dest],
            inserts,
        );
        let f2 = check_stage(&t0, Some(&f1), &es2, &t1).unwrap();
        assert_eq!(image(&f2, &t0)[b"/s/a.cc".as_slice()], b"aa QQ cc aa QQ cc\n");
        let i = f2
            .edits
            .iter()
            .position(|e| e.file == 0 && e.lo == 9 && e.hi == 11)
            .expect("destination edit");
        let prov = &f2.flat.as_ref().unwrap().provenance[i];
        assert_eq!(
            prov.origins.iter().map(|o| (o.pass, o.lo, o.hi)).collect::<Vec<_>>(),
            [(2, 3, 5), (2, 9, 11)]
        );
        assert_eq!(prov.subjects, [d(0x66), d(0x77)]);
        assert_eq!(f2.edits[i].subjects, prov.subjects);

        // Check each field independently. The writer survives in the
        // source file, but none of its bytes reached this destination.
        let writer = &f1.flat.as_ref().unwrap().provenance[0];
        let mut wrong = f2.clone();
        wrong.flat.as_mut().unwrap().provenance[i].origins.insert(0, writer.origins[0]);
        assert!(check_copy_writers(&f1, &es2, &wrong).is_err());
        let mut wrong = f2.clone();
        wrong.flat.as_mut().unwrap().provenance[i].subjects.insert(0, d(0x55));
        assert!(check_copy_writers(&f1, &es2, &wrong).is_err());
        let mut wrong = f2;
        wrong.edits[i].subjects.insert(0, d(0x55));
        assert!(check_copy_writers(&f1, &es2, &wrong).is_err());
    }
}

/// A copied insertion has its own (offset, side, rank) identity. Read
/// through two carried edits, one of which supplies a third file's writer.
#[test]
fn m4_insert_copy_keeps_only_the_writers_of_surviving_runs() {
    let t0 = MemFiles::from_pairs(&[
        (b"/s/0.h", b"un\n"),
        (b"/s/a.cc", b"AA BB CC DD EE FF GG\n"),
        (b"/s/b.cc", b"zz\n"),
        (b"/s/c.cc", b"HH\n"),
    ]);
    let mut edits = Vec::new();
    for (i, word) in
        [b"aa", b"bb", b"cc", b"dd", b"ee", b"ff", b"gg", b"hh"].into_iter().enumerate()
    {
        let lo = if i == 7 { 0 } else { 3 * i as u64 };
        let pieces = if i == 4 { vec![] } else { vec![Piece::Literal(word.to_vec())] };
        let mut edit = make_edit(u64::from(i == 7), lo, lo + 2, pieces);
        edit.subjects = vec![d(0x10 + i as u8)];
        edits.push(edit);
    }
    let es1 = make_set(1, vec![t0.file_ref(b"/s/a.cc"), t0.file_ref(b"/s/c.cc")], edits, vec![]);
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let t1 = MemFiles(image(&f1, &t0));
    assert_eq!(t1.0[b"/s/a.cc".as_slice()], b"aa bb cc dd  ff gg\n");
    let mut first = make_edit(1, 6, 8, vec![Piece::Literal(b"yy".to_vec())]);
    first.subjects = vec![d(0x21)];
    let mut second = make_edit(1, 9, 11, vec![Piece::Copy(Place { file: 3, lo: 0, hi: 2 })]);
    second.subjects = vec![d(0x22)];
    for (side, at) in [(Side::After, 2), (Side::Before, 0)] {
        let insertion = make_insert(
            2,
            at,
            side,
            3,
            TokenRange { lo: 0, hi: 2 },
            vec![
                // Settlement prunes the unedited source /s/0.h from the file table.
                Piece::Copy(Place { file: 0, lo: 0, hi: 2 }),
                // Exclude the writers ending at 2 and starting at 16.
                Piece::Copy(Place { file: 1, lo: 2, hi: 16 }),
            ],
        );
        let es2 = make_set(
            2,
            t1.0.keys().map(|p| t1.file_ref(p)).collect(),
            vec![first.clone(), second.clone()],
            vec![insertion],
        );
        let flat = check_stage(&t0, Some(&f1), &es2, &t1).unwrap();
        assert!(flat.file_index(b"/s/0.h").is_none());
        let dst = flat.file_index(b"/s/b.cc").unwrap();
        let edit = flat.edits.iter().find(|e| e.file == dst).unwrap();
        // bb, ff, the hh carried by the second edit, both children and the insertion.
        assert_eq!(edit.subjects, [d(0x11), d(0x15), d(0x17), d(0x21), d(0x22), d(0x99)]);
    }
}

fn source_node(
    after: &slip_model::landings::Layout<'_>,
    file: u64,
    site: &slip_model::editset::ProvenanceSite,
) -> usize {
    match site.insertion {
        None => after
            .set
            .edits
            .iter()
            .position(|e| (e.file, e.lo, e.hi) == (file, site.lo, site.hi))
            .unwrap(),
        Some(i) => {
            after.edits()
                + after
                    .set
                    .insertions
                    .edits
                    .iter()
                    .position(|e| (e.file, e.at, e.side, e.rank) == (file, site.lo, i.side, i.rank))
                    .unwrap()
        }
    }
}

/// Each base root includes the origins of all children it carries, even if
/// a later edit overwrites it. Use the layout graph, independent of slicing.
fn prior_writers(before: &slip_model::landings::Layout<'_>, flat: &EditSet) -> Vec<EditProvenance> {
    let base = before.set;
    let remap: Vec<_> = base.files.iter().map(|f| flat.file_index(&f.path).unwrap()).collect();
    let mut rows: Vec<_> =
        base.flat.as_ref().unwrap().provenance.iter().map(|p| p.remap_files(&remap)).collect();
    for &index in &before.order {
        for copy in before.copies_of(index) {
            for &child in before.carried(copy) {
                let source = rows[child].clone();
                rows[index].merge(&source);
            }
        }
    }
    rows
}

/// Compare each destination's exact writer set. The local history comes
/// from roots absorbed in the destination's original range. For copies,
/// label every byte by its prior writer and exclude the inputs replaced
/// by carried children. Those children supply their own sources.
fn check_copy_writers(base: &EditSet, set: &EditSet, flat: &EditSet) -> Result<(), String> {
    use slip_model::landings::layout;
    let before = layout(base).unwrap();
    let after = layout(set).unwrap();
    let prior = prior_writers(&before, flat);
    let mut writers = BTreeMap::new();
    for (file, input) in base.files.iter().enumerate() {
        let mut bytes = Vec::new();
        let mut deletions = Vec::new();
        let mut cursor = 0;
        for &index in &before.children[before.root(file)] {
            let e = before.edit(index);
            bytes.extend(std::iter::repeat_n(None, (e.lo - cursor) as usize));
            if before.lengths[index] == 0 {
                deletions.push((bytes.len() as u64, index));
            }
            bytes.extend(std::iter::repeat_n(Some(index), before.lengths[index] as usize));
            cursor = e.hi;
        }
        bytes.extend(std::iter::repeat_n(None, (input.size - cursor) as usize));
        writers.insert(&input.path, (bytes, deletions));
    }
    for (dest, prov) in flat.edits.iter().zip(&flat.flat.as_ref().unwrap().provenance) {
        let mut expected = EditProvenance::default();
        if let Some(file) = base.file_index(&flat.files[dest.file as usize].path) {
            for &i in &before.children[before.root(file as usize)] {
                let e = before.edit(i);
                if dest.lo <= e.lo && e.hi <= dest.hi {
                    expected.merge(&prior[i]);
                }
            }
        }
        for site in prov.origins.iter().filter(|s| s.pass == set.round) {
            let file = set.file_index(&flat.files[site.file as usize].path).unwrap();
            let node = source_node(&after, file, site);
            let subjects = if node < after.edits() {
                &after.edit(node).subjects
            } else {
                &after.insert_edit(node).subjects
            };
            expected.merge(&EditProvenance {
                origins: vec![*site],
                subjects: subjects.clone(),
                ..Default::default()
            });
            for c in after.copies_of(node) {
                let Some((bytes, deletions)) = writers.get(&set.files[c.file].path) else {
                    continue;
                };
                // A non-materialized slice also carries deletion history at
                // seams strictly inside a copied run. These wrote no bytes.
                if set.insertions.edits.is_empty() {
                    for &(at, index) in deletions {
                        if c.lo < at
                            && at < c.hi
                            && after.carried(c).iter().all(|&idx| {
                                let e = after.edit(idx);
                                at < e.lo || e.hi < at
                            })
                        {
                            expected.merge(&prior[index]);
                        }
                    }
                }
                for at in c.lo..c.hi {
                    let Some(index) = bytes[at as usize] else { continue };
                    if after.carried(c).iter().any(|&idx| {
                        let e = after.edit(idx);
                        e.lo <= at && at < e.hi
                    }) {
                        continue;
                    }
                    expected.merge(&prior[index]);
                }
            }
        }
        if prov.origins != expected.origins
            || prov.subjects != expected.subjects
            || dest.subjects != expected.subjects
        {
            return Err(format!(
                "destination {dest:?} has {prov:?}, expected origins {:?}, subjects {:?}",
                expected.origins, expected.subjects
            ));
        }
    }
    Ok(())
}

fn round_trip(flat: &EditSet) -> Result<(), String> {
    let decoded = EditSet::from_bytes(&flat.to_bytes()).map_err(|e| e.to_string())?;
    if &decoded != flat {
        return Err("flat wire round-trip".into());
    }
    Ok(())
}

/// Compare whole images, including files that have disappeared from
/// the output edit set. No flatten error is filtered as a bad input.
fn check_stage(
    t0: &MemFiles,
    base: Option<&EditSet>,
    set: &EditSet,
    previous: &MemFiles,
) -> Result<EditSet, String> {
    let flat = match base {
        None => settle_to_flat(set, 1, t0),
        Some(f) => flatten(f, set, set.round, t0),
    }
    .map_err(|e| format!("composition: {e:?}"))?;
    round_trip(&flat)?;
    if let Some(f) = base {
        assert_i4(f, set, &flat, t0).map_err(|e| format!("I4: {e:?}"))?;
    }
    if image(&flat, t0) != image(set, previous) {
        return Err("sequential bytes differ".into());
    }
    // Compare actual source sites, including file identity after remapping.
    // Check the history as well as the edits with live bytes.
    let section = flat.flat.as_ref().unwrap();
    let recorded = |pass, file: &[u8], lo, hi, ins| {
        section.provenance.iter().chain(&section.cancelled).flat_map(|p| &p.origins).any(|o| {
            o.pass == pass
                && flat.files[o.file as usize].path == file
                && o.lo == lo
                && o.hi == hi
                && o.insertion.map(|i| (i.side, i.rank, i.token)) == ins
        })
    };
    for e in &set.edits {
        let path = &set.files[e.file as usize].path;
        if !recorded(set.round, path, e.lo, e.hi, None) {
            return Err(format!("lost new origin {path:?} {}..{}", e.lo, e.hi));
        }
    }
    for i in &set.insertions.edits {
        let path = &set.files[i.file as usize].path;
        if !recorded(set.round, path, i.at, i.at, Some((i.side, i.rank, i.token))) {
            return Err(format!("lost insertion {i:?}"));
        }
    }
    if let Some(f) = base {
        check_copy_writers(f, set, &flat)?;
        let prior = f.flat.as_ref().unwrap();
        for p in prior.provenance.iter().chain(&prior.cancelled) {
            for o in &p.origins {
                if !recorded(
                    o.pass,
                    &f.files[o.file as usize].path,
                    o.lo,
                    o.hi,
                    o.insertion.map(|i| (i.side, i.rank, i.token)),
                ) {
                    return Err(format!("lost prior origin {o:?}"));
                }
            }
        }
    }
    Ok(flat)
}

/// Reduce the failing pass without changing its input image. Rebuild
/// file numbers on every removal and reject invalid candidate layouts.
fn shrink_stage(
    t0: &MemFiles,
    base: Option<&EditSet>,
    previous: &MemFiles,
    mut set: EditSet,
) -> EditSet {
    loop {
        let mut smaller = None;
        for i in 0..set.edits.len() + set.insertions.edits.len() {
            let mut edits = set.edits.clone();
            let mut inserts = set.insertions.edits.clone();
            if i < edits.len() {
                edits.remove(i);
            } else {
                inserts.remove(i - edits.len());
            }
            let candidate = make_set(set.round, set.files.clone(), edits, inserts);
            if usable(&candidate, previous) && check_stage(t0, base, &candidate, previous).is_err()
            {
                smaller = Some(candidate);
                break;
            }
        }
        let Some(next) = smaller else { return set };
        set = next;
    }
}

fn exercise_wide(insertions: bool) {
    let trials: usize = std::env::var("SLIP_I4_TRIALS").map_or(4000, |s| s.parse().unwrap());
    let mut rng = Rng(0x5eed);
    let mut tested = [0usize; 3];
    let mut copied = [0usize; 3];
    let mut nested = [0usize; 3];
    for trial in 0..trials {
        let mut original = BTreeMap::new();
        for (i, path) in [b"/s/a.cc".as_slice(), b"/s/b.cc", b"/s/c.h"].iter().enumerate() {
            let bytes = if (trial + i) % 11 == 0 { Vec::new() } else { rand_source(&mut rng, 8) };
            original.insert(path.to_vec(), bytes);
        }
        let t0 = MemFiles(original);
        let mut previous = t0.clone();
        let mut base = None;
        for pass in 0..3 {
            let files: Vec<_> = previous.0.keys().map(|p| previous.file_ref(p)).collect();
            let bytes: Vec<_> = previous.0.values().cloned().collect();
            let ins = rng.range(3) == 0 && insertions;
            let set = gen_wide(&mut rng, pass as u64 + 1, &files, &bytes, ins);
            if !usable(&set, &previous) {
                break;
            }
            let flat = check_stage(&t0,base.as_ref(),&set,&previous).unwrap_or_else(|err|{
                let small = shrink_stage(&t0,base.as_ref(),&previous,set.clone());
                panic!("I4 seed 0x5eed trial {trial} pass {} insertions {insertions}: {err}\nT0 {:?}\nbase {base:?}\nshrunk {small:?}",pass+1,t0.0);
            });
            tested[pass] += 1;
            copied[pass] += usize::from(
                set.edits.iter().flat_map(|e| &e.pieces).any(|p| matches!(p, Piece::Copy(_))),
            );
            nested[pass] += usize::from(
                set.edits.windows(2).any(|w| w[0].file == w[1].file && w[1].lo < w[0].hi),
            );
            previous = MemFiles(image(&set, &previous));
            base = Some(flat);
        }
    }
    eprintln!(
        "I4 trials {trials}, insertions {insertions}, valid {tested:?}, copies {copied:?}, nested {nested:?}"
    );
    assert!(copied.iter().chain(&nested).all(|&n| n > 0));
}

#[test]
fn m4_wide_i4_with_insertions() {
    exercise_wide(true);
}
#[test]
fn m4_wide_i4_without_insertions() {
    exercise_wide(false);
}

/// Seed 0x5eed trial 25654, reduced to the two cancelling sites.
#[test]
fn m4_cancelled_insertion_keeps_both_passes_and_rungs() {
    use slip_model::formats::{dump, undump};
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"z02\n"), (b"/s/0.cc", b"b\n")]);
    let input = make_set(
        1,
        vec![t0.file_ref(b"/s/a.cc")],
        vec![],
        vec![make_insert(
            0,
            0,
            Side::Before,
            0,
            TokenRange { lo: 0, hi: 3 },
            vec![Piece::Literal(b"fade;".to_vec())],
        )],
    );
    let f1 = slip_apply::flatten::settle_to_flat_with_rungs(&input, 1, &[], &[3], &t0).unwrap();
    assert_eq!(image(&f1, &t0)[b"/s/a.cc".as_slice()], b"fade; z02\n");
    let remove =
        make_set(2, post_file_refs(&f1, &t0).unwrap(), vec![make_edit(0, 0, 6, vec![])], vec![]);
    let f2 = flatten_with_rungs(&f1, &remove, 2, &[7], &[], &t0).unwrap();
    assert_i4(&f1, &remove, &f2, &t0).unwrap();
    assert!(!f2.has_edits());
    assert!(!f2.has_insertions());
    assert!(build_flat(&f2, &t0).is_err());
    let section = f2.flat.as_ref().unwrap();
    assert!(section.provenance.is_empty());
    assert_eq!(section.cancelled.len(), 1);
    let origins = &section.cancelled[0].origins;
    assert_eq!(
        origins.iter().map(|o| (o.pass, o.file, o.lo, o.hi, o.rung)).collect::<Vec<_>>(),
        [(1, 0, 0, 0, 3), (2, 0, 0, 6, 7)]
    );
    assert!(origins[0].insertion.is_some());
    let bytes = f2.to_bytes();
    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"cancelled\""));
    assert_eq!(undump(&slip_model::json::parse(text.as_bytes()).unwrap()).unwrap(), bytes);
    let restored = EditSet::from_bytes(&bytes).unwrap();
    assert_eq!(restored, f2);
    let mut invalid = restored.clone();
    invalid.flat.as_mut().unwrap().cancelled[0].origins.pop();
    assert!(invalid.validate().unwrap_err().contains("cancelled"));
    // A third pass introduces an earlier file and shifts the file index.
    let es3 = make_set(
        3,
        vec![t0.file_ref(b"/s/0.cc")],
        vec![make_edit(0, 0, 1, vec![Piece::Literal(b"x".to_vec())])],
        vec![],
    );
    let f3 = flatten(&restored, &es3, 3, &t0).unwrap();
    assert_i4(&restored, &es3, &f3, &t0).unwrap();
    let history = &f3.flat.as_ref().unwrap().cancelled;
    assert_eq!(history.len(), 1);
    assert!(history[0].origins.iter().all(|o| f3.files[o.file as usize].path == b"/s/a.cc"));
}

#[path = "wide/candidates.rs"]
mod candidates;

fn empty_base() -> EditSet {
    let mut base=make_flat_set(0,vec![],vec![]);
    base.basis=slip_model::editset::basis_id(&[]);
    base
}
