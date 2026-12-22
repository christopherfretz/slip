//! R5 relationships that independent per-pass sampling would rarely hit.
//! Each trial generates all histories without filtering any input.
use super::*;
use crate::record_controls::{refusal, residue, seen};

pub(crate) fn exercise(trial: u64) {
    // Cycle all lengths and file counts without consuming the byte RNG.
    let trial = trial % 12;
    file_holes(trial);
    point_claim(trial);
    disjoint_files(trial);
    cross_file_records(trial);
    reversed_cancellations(trial);
    cancellations(trial);
}

fn stage(files: &MemFiles, base: Option<&EditSet>, next: &EditSet, pass: u64) -> EditSet {
    next.validate().unwrap();
    let flat = match base {
        None => settle_to_flat(next, pass, files).unwrap(),
        Some(prior) => flatten(prior, next, pass, files).unwrap(),
    };
    check(base, next, &flat).unwrap();
    flat
}

// The first pass places two kinds of refusals and their pins in a live
// file. The next introduces one to three files before it with only
// unadmitted refusals. Renumber all the records when those files disappear.
fn file_holes(trial: u64) {
    let holes = 1 + trial % 3;
    let n = 9 + trial;
    let mut files = MemFiles::from_pairs(&[(b"/z", &vec![b'a'; n as usize])]);
    let mut first = make_set(
        10 + trial,
        vec![files.file_ref(b"/z")],
        vec![make_edit(0, 0, 1, vec![Piece::Literal(vec![b'b'])])],
        vec![],
    );
    let at = 2 + trial % 4;
    let place = Place { file: 0, lo: n - 2, hi: n };
    let insert = InsertSite { file: 0, at, side: Side::Before, rank: 1 };
    let mut range = refusal(0, place.lo, n);
    range.cause = Cause::Contested;
    range.reason = Reason::None;
    range.other = Some(Place { file: 0, lo: 0, hi: 1 });
    first.refusals.push(range);
    first.insertions.refusals.push(InsertRefusal {
        file: 0,
        at,
        side: insert.side,
        rank: insert.rank,
        cause: Cause::Contested,
        reason: Reason::None,
        subject: None,
        display: None,
        macro_site: None,
        other: Some(place),
        other_insert: None,
        observers: 1,
        first: vec![d(2)],
    });
    first.residue.push(residue(b"/z", at, at, "contested"));
    first.residue.push(residue(b"/z", place.lo, n, "contested"));
    first.pins.push(PinEntry { site: PinSite::Insert(insert), pins: vec![], reasons: vec![] });
    first.pins.push(PinEntry { site: PinSite::Range(place), pins: vec![], reasons: vec![] });
    first.pins.sort_by_key(|p| p.site);
    decorate(&mut first, Place { file: 0, lo: 0, hi: 1 });
    first.instances.push(seen(7, place));
    first.instances.sort_by(|a, b| a.instance.cmp(&b.instance));
    let base = stage(&files, None, &first, 1);
    let mut second = make_set(
        2,
        post_file_refs(&base, &files).unwrap(),
        vec![make_edit(0, 0, 1, vec![Piece::Literal(vec![b'c'])])],
        vec![],
    );
    for i in 0..holes {
        let path = format!("/{i}").into_bytes();
        files.0.insert(path.clone(), b"x".to_vec());
        second.files.insert(i as usize, files.file_ref(&path));
        second.refusals.push(refusal(i, 0, 1));
    }
    second.edits[0].file = holes;
    let edit = Place { file: holes, lo: 0, hi: 1 };
    // Two passes independently tell us the same thing at the same home.
    second.changed.clone_from(&first.changed);
    second.changed[0].place = edit;
    let mut earlier = second.changed[0].clone();
    earlier.key = d(1);
    second.changed.insert(0, earlier);
    second.reports.clone_from(&first.reports);
    second.reports[0].report.place = Some(edit);
    let mut duplicate = first.instances.iter().find(|s| s.instance.place.lo == 0).unwrap().clone();
    duplicate.instance.place = edit;
    second.instances.push(duplicate);
    second.refusals.push(refusal(holes, 1, 2));
    second.instances.push(seen(9, Place { file: holes, lo: 1, hi: 2 }));
    second.instances.sort_by(|a, b| a.instance.cmp(&b.instance));
    let flat = stage(&files, Some(&base), &second, 2);
    assert_eq!(flat.files.len(), 1);
    assert_eq!(flat.round, first.round);
    assert_eq!((flat.changed.len(), flat.reports.len(), flat.instances.len()), (2, 1, 2));
}

fn insertion(file: u64, at: u64, piece: Piece) -> InsertEdit {
    make_insert(file, at, Side::Before, 0, TokenRange { lo: at, hi: at + 1 }, vec![piece])
}

// Generate the anchor strictly inside the last pass's replacement.
// Projection collapses the claim before recomputing overlap.
fn point_claim(trial: u64) {
    let at = 2 + 2 * trial;
    let bytes = b"a ".repeat((trial + 3) as usize);
    let files = MemFiles::from_pairs(&[(b"/p", &bytes)]);
    let first = make_set(
        1,
        vec![files.file_ref(b"/p")],
        vec![],
        vec![insertion(0, at, Piece::Literal(b"x;".to_vec()))],
    );
    let base = stage(&files, None, &first, 1);
    let mut second = make_set(
        2,
        post_file_refs(&base, &files).unwrap(),
        vec![make_edit(0, at, at + 1, vec![Piece::Literal(b"y".to_vec())])],
        vec![],
    );
    decorate(&mut second, Place { file: 0, lo: at, hi: at + 1 });
    let mid = stage(&files, Some(&base), &second, 2);
    let refs = post_file_refs(&mid, &files).unwrap();
    let len = refs[0].size;
    let third =
        make_set(3, refs, vec![make_edit(0, 0, len, vec![Piece::Literal(b"z".to_vec())])], vec![]);
    let flat = stage(&files, Some(&mid), &third, 3);
    assert_eq!(flat.changed[0].place, Place { file: 0, lo: at, hi: at });
    assert!(!flat.changed[0].in_force);
}

// A previous insertion is erased in the last file. A new insertion
// located in the first file copies two deleted pieces from the last.
// The raw histories discover the cancelled rows in reverse file order.
fn cancellations(trial: u64) {
    let at = 8 + 2 * trial;
    let bytes = b"a ".repeat((trial + 6) as usize);
    let files = MemFiles::from_pairs(&[(b"/a", b" "), (b"/z", &bytes)]);
    let first = make_set(
        1,
        vec![files.file_ref(b"/z")],
        vec![make_edit(0, 0, 3, vec![Piece::Literal(b"b c".to_vec())])],
        vec![insertion(0, at, Piece::Literal(b"q;".to_vec()))],
    );
    let base = stage(&files, None, &first, 1);
    let mut refs = post_file_refs(&base, &files).unwrap();
    let len = refs[0].size - bytes.len() as u64;
    refs.insert(0, files.file_ref(b"/a"));
    let from = 4 + trial;
    let second = make_set(
        2,
        refs,
        vec![
            make_edit(1, from, from + 1, vec![]),
            make_edit(1, from + 1, from + 2, vec![]),
            make_edit(1, at - 1, at, vec![Piece::Literal(b" ".to_vec())]),
            make_edit(1, at, at + len, vec![]),
        ],
        vec![insertion(0, 0, Piece::Copy(Place { file: 1, lo: from, hi: from + 2 }))],
    );
    let mut flat = stage(&files, Some(&base), &second, 2);
    let [empty, erased] = flat.flat.as_mut().unwrap().cancelled.as_mut_slice() else {
        panic!("trial {trial}: {:?}", flat.flat.as_ref().unwrap().cancelled)
    };
    assert_eq!((empty.origins[0].file, erased.origins[0].file), (0, 1));
    // The touching replacement immediately to the left deleted no insertion byte.
    assert!(!erased.origins.iter().any(|o| o.pass == 2 && o.hi == at));
    // Move one cancellation witness inside a real replacement of pass 1.
    // There must be no permission to use that range as a pass-2 witness.
    let rep = empty.origins.iter_mut().find(|o| o.insertion.is_none()).unwrap();
    (rep.lo, rep.hi) = (1, 2);
    empty.origins.sort();
    assert!(flat.validate().is_err(), "trial {trial} counted another pass's witness");
}

// A later file covers exactly the offsets of the claim. The first file
// either has no edits, has an edit ending at the claim, or shares one byte.
fn disjoint_files(trial: u64) {
    let lo = trial + 2;
    let hi = lo + 1 + trial % 4;
    let bytes = vec![b'a'; hi as usize + 1];
    let files = MemFiles::from_pairs(&[(b"/a", &bytes), (b"/b", &bytes)]);
    let edit = |file, start, end| make_edit(file, start, end, vec![Piece::Literal(vec![b'X'])]);
    let overlaps = trial % 3 == 2;
    // make_set prunes files before claims are attached. Keep both
    // file identities until the claim can take the first edit's place.
    let edits = vec![edit(0, lo - 1, lo + u64::from(overlaps)), edit(1, lo, hi)];
    let mut pass = make_set(1, vec![files.file_ref(b"/a"), files.file_ref(b"/b")], edits, vec![]);
    if trial.is_multiple_of(3) {
        pass.edits.remove(0);
    }
    let place = Place { file: 0, lo, hi };
    pass.changed.push(Exempt {
        key: d(4),
        place,
        reason: b"changed".to_vec(),
        in_force: overlaps,
        observers: 1,
        first: vec![d(4)],
    });
    // Search for /b must also skip any edit of /a with overlapping offsets.
    let later = Place { file: 1, lo, hi };
    pass.changed.push(Exempt {
        key: d(5),
        place: later,
        in_force: true,
        ..pass.changed[0].clone()
    });
    let flat = stage(&files, None, &pass, 1);
    let claims: Vec<_> = flat.changed.iter().map(|c| (c.place, c.in_force)).collect();
    assert_eq!(claims, [(place, overlaps), (later, true)]);
}

// Two otherwise identical claims name different files. In the next pass
// only /a covers the offsets of an unadmitted instance in /b.
fn cross_file_records(trial: u64) {
    let lo = 2 + trial;
    let hi = lo + 1 + trial % 4;
    let end = hi + 3;
    let bytes = vec![b'a'; end as usize];
    let files = MemFiles::from_pairs(&[(b"/a", &bytes), (b"/b", &bytes)]);
    let later = |file, byte| make_edit(file, hi + 1, end, vec![Piece::Literal(vec![byte; 2])]);
    let mut first = make_set(
        1,
        vec![files.file_ref(b"/a"), files.file_ref(b"/b")],
        vec![later(0, b'x'), later(1, b'x')],
        vec![],
    );
    for file in 0..2 {
        first.changed.push(Exempt {
            key: d(4),
            place: Place { file, lo, hi },
            reason: b"changed".to_vec(),
            in_force: false,
            observers: 1,
            first: vec![d(4)],
        });
    }
    let base = stage(&files, None, &first, 1);
    assert_eq!(base.files, first.files);
    assert_eq!(base.changed, first.changed);
    let mut second = make_set(
        2,
        post_file_refs(&base, &files).unwrap(),
        vec![make_edit(0, 0, end, vec![Piece::Literal(vec![b'y'])]), later(1, b'z')],
        vec![],
    );
    second.refusals.push(refusal(1, lo, hi));
    second.instances.push(seen(7, Place { file: 1, lo, hi }));
    let flat = stage(&files, Some(&base), &second, 2);
    assert!(flat.refusals.is_empty());
    assert!(flat.instances.is_empty());
    let mut expected = first.changed;
    expected[0].in_force = true;
    assert_eq!(flat.changed, expected);
}

// Erase two complete insertions. The first file has the higher offset,
// so ordering the new cancellation rows by offset alone reverses them.
fn reversed_cancellations(trial: u64) {
    let offsets = [8 + 2 * trial, 2 + 2 * (trial % 3)];
    let bytes = b"a ".repeat((trial + 6) as usize);
    let files = MemFiles::from_pairs(&[(b"/a", &bytes), (b"/b", &bytes)]);
    let first = make_set(
        1,
        vec![files.file_ref(b"/a"), files.file_ref(b"/b")],
        vec![],
        vec![
            insertion(0, offsets[0], Piece::Literal(b"x;".to_vec())),
            insertion(1, offsets[1], Piece::Literal(b"y;".to_vec())),
        ],
    );
    let base = stage(&files, None, &first, 1);
    let refs = post_file_refs(&base, &files).unwrap();
    let ends = [0, 1].map(|i| offsets[i] + refs[i].size - bytes.len() as u64);
    let second = make_set(
        2,
        refs,
        vec![make_edit(0, offsets[0], ends[0], vec![]), make_edit(1, offsets[1], ends[1], vec![])],
        vec![],
    );
    let flat = stage(&files, Some(&base), &second, 2);
    assert_eq!(flat.files, first.files);
    assert!(flat.edits.is_empty());
    let rows = &flat.flat.as_ref().unwrap().cancelled;
    assert_eq!(rows.len(), 2);
    for (i, row) in rows.iter().enumerate() {
        let file = i as u64;
        let at = offsets[i];
        let origins: Vec<_> = row
            .origins
            .iter()
            .map(|o| (o.pass, o.file, o.lo, o.hi, o.insertion.is_some()))
            .collect();
        assert_eq!(origins, [(1, file, at, at, true), (2, file, at, ends[i], false)]);
    }
}
