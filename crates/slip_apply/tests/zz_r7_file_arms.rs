//! Review probes (round 7): the FILE key of two-key comparisons in the
//! flat record code. Each case puts a record of a later file at offsets
//! that sort or overlap differently from an earlier file's.
#![allow(unused, clippy::all, clippy::pedantic)]

mod common;

use common::{copy, edit, key_id, lit, set};
use slip_apply::flatten::{build_flat, flatten, post_file_refs, settle_to_flat};
use slip_model::edits::{Instance, Piece, Place, Reason};
use slip_model::edits::{Side, TokenRange, tiers};
use slip_model::editset::{Cause, EditSet, Exempt, InsertEdit, Refusal, Seen};

fn insert(file: u64, at: u64, text: &[u8], k: u8) -> InsertEdit {
    InsertEdit {
        file,
        at,
        side: Side::Before,
        rank: 0,
        token: TokenRange { lo: at, hi: at + 1 },
        pieces: vec![lit(text)],
        subjects: vec![key_id(k)],
        tiers: tiers::T0,
        macro_site: None,
        notes: vec![],
        observers: 1,
        votes: 1,
        first: vec![key_id(k)],
    }
}

fn exempt(k: u8, p: Place, in_force: bool) -> Exempt {
    Exempt {
        key: key_id(k),
        place: p,
        reason: b"changed".to_vec(),
        in_force,
        observers: 1,
        first: vec![key_id(k)],
    }
}

fn file_of(set: &EditSet, path: &[u8]) -> u64 {
    set.files.iter().position(|f| f.path == path).unwrap() as u64
}

/// records.rs union_records dedup of `changed`: equal key, reason and
/// offsets in two different files are two claims, not one.
#[test]
fn zz_equal_claims_in_two_files_stay_two() {
    let (mut one, _, t0) = set(
        &[("/a", b"abcdefgh"), ("/b", b"abcdefgh")],
        vec![edit(0, 6, 7, vec![lit(b"G")]), edit(1, 6, 7, vec![lit(b"G")])],
    );
    one.changed.push(exempt(4, Place { file: 0, lo: 2, hi: 4 }, false));
    one.changed.push(exempt(4, Place { file: 1, lo: 2, hi: 4 }, false));
    one.validate().unwrap();
    let f1 = settle_to_flat(&one, 1, &t0).unwrap();
    f1.validate().unwrap();
    let (a, b) = (file_of(&f1, b"/a"), file_of(&f1, b"/b"));
    let c: Vec<_> = f1.changed.iter().map(|c| c.place).collect();
    assert_eq!(
        c,
        vec![Place { file: a, lo: 2, hi: 4 }, Place { file: b, lo: 2, hi: 4 }],
        "a claim of /b was merged into the equal claim of /a"
    );
}

/// records.rs union_records sort of `changed`: (key, place, reason) with
/// the place's file first. /a's claim sits at a higher offset than /b's.
#[test]
fn zz_claims_of_one_key_sort_by_file_first() {
    let (mut one, _, t0) = set(
        &[("/a", b"abcdefgh"), ("/b", b"abcdefgh")],
        vec![edit(0, 6, 7, vec![lit(b"G")]), edit(1, 6, 7, vec![lit(b"G")])],
    );
    one.changed.push(exempt(4, Place { file: 0, lo: 4, hi: 5 }, false));
    one.changed.push(exempt(4, Place { file: 1, lo: 1, hi: 2 }, false));
    one.validate().unwrap();
    let f1 = settle_to_flat(&one, 1, &t0);
    eprintln!("settle_to_flat: {:?}", f1.as_ref().map(|f| f.validate()));
    let f1 = f1.unwrap();
    f1.validate().unwrap();
    let (a, b) = (file_of(&f1, b"/a"), file_of(&f1, b"/b"));
    let c: Vec<_> = f1.changed.iter().map(|c| c.place).collect();
    assert_eq!(c, vec![Place { file: a, lo: 4, hi: 5 }, Place { file: b, lo: 1, hi: 2 }]);
}

/// records.rs cancellations `added.sort_by_key(|(file, lo, _)| (*file, *lo))`:
/// pass 1 inserts in /a at 8 and in /b at 1; pass 2 deletes both inserted
/// texts whole. The two new cancelled rows are in FILE and range order.
#[test]
fn zz_new_cancelled_rows_in_file_order_across_files() {
    let base: &[u8] = b"a b c d e";
    let (mut one, _, t0) = set(
        &[("/a", base), ("/b", base)],
        vec![edit(0, 0, 1, vec![lit(b"a")]), edit(1, 0, 1, vec![lit(b"a")])],
    );
    one.edits.clear();
    one.insertions.edits.push(insert(0, 8, b"XY", 8));
    one.insertions.edits.push(insert(1, 2, b"PQ", 9));
    one.validate().unwrap();
    let f1 = settle_to_flat(&one, 1, &t0).unwrap();
    let built = build_flat(&f1, &t0).unwrap();
    let post = |path: &[u8]| -> Vec<u8> {
        let f = built.overlay.files.iter().find(|f| f.path == path).unwrap();
        built.blobs.iter().find(|(d, _)| *d == f.post.content).unwrap().1.clone()
    };
    let (ta, tb) = (post(b"/a"), post(b"/b"));
    // The inserted text of each file: where T1 and T0 first differ.
    let span = |t: &[u8]| {
        let p = (0..base.len()).take_while(|&i| t[i] == base[i]).count() as u64;
        (p, p + (t.len() - base.len()) as u64)
    };
    let ((alo, ahi), (blo, bhi)) = (span(&ta), span(&tb));
    eprintln!("T1 /a {:?} [{alo},{ahi}) /b {:?} [{blo},{bhi})", String::from_utf8_lossy(&ta), String::from_utf8_lossy(&tb));
    assert!(blo < alo, "the /b insertion must sit at a lower offset");
    let (mut two, _, _) = set(
        &[("/a", ta.as_slice()), ("/b", tb.as_slice())],
        vec![edit(0, alo, ahi, vec![]), edit(1, blo, bhi, vec![])],
    );
    two.round = 2;
    two.validate().unwrap();
    let f2 = flatten(&f1, &two, 2, &t0).unwrap();
    f2.validate().unwrap();
    let rows = &f2.flat.as_ref().unwrap().cancelled;
    let paths: Vec<_> = rows
        .iter()
        .map(|r| String::from_utf8_lossy(&f2.files[r.origins[0].file as usize].path).into_owned())
        .collect();
    eprintln!("cancelled rows by file: {paths:?}");
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(paths, ["/a", "/b"], "new cancelled rows are not in file order");
}

/// editset.rs `edited_instance` (flat branch), read by records.rs
/// union_records: an instance of /b whose pass carries no refusal and no
/// edit of /b is dropped, even when an edit of /a covers its offsets.
#[test]
fn zz_instance_is_not_kept_by_an_edit_of_another_file() {
    // later_b: /b also has an edit AFTER the instance in pass 2, so /b
    // stays named whatever happens to the instance.
    for later_b in [true, false] {
        let (mut one, _, t0) = set(
            &[("/a", b"abcdefghij"), ("/b", b"abcdefghij")],
            vec![edit(0, 0, 1, vec![lit(b"x")]), edit(1, 0, 1, vec![lit(b"x")])],
        );
        one.edits.truncate(1);
        one.files.truncate(1);
        one.validate().unwrap();
        let f1 = settle_to_flat(&one, 1, &t0).unwrap();
        let (mut two, _, _) = set(
            &[("/a", b"xbcdefghij"), ("/b", b"abcdefghij")],
            vec![edit(0, 0, 10, vec![lit(b"Y")]), edit(1, 6, 7, vec![lit(b"G")])],
        );
        if !later_b {
            two.edits.truncate(1);
        }
        two.round = 2;
        two.refusals.push(Refusal {
            cause: Cause::SiteRefused,
            file: Some(1),
            lo: 2,
            hi: 4,
            reason: Reason::MacroBody,
            subject: None,
            display: None,
            macro_site: None,
            other: None,
            observers: 1,
            first: vec![key_id(2)],
        });
        two.instances.push(Seen {
            instance: Instance {
                place: Place { file: 1, lo: 2, hi: 4 },
                spec: Some(key_id(7)),
                display: "i".into(),
                subjects: vec![],
            },
            observers: 1,
            first: vec![key_id(7)],
        });
        two.validate().unwrap();
        let f2 = flatten(&f1, &two, 2, &t0);
        eprintln!(
            "later_b {later_b}: flatten {:?}",
            f2.as_ref().map(|f| (f.validate(), f.instances.len(), f.refusals.len()))
        );
        let f2 = f2.unwrap();
        f2.validate().unwrap();
        assert!(f2.refusals.is_empty(), "no residue: the refusal is not admitted");
        assert!(f2.instances.is_empty(), "later_b {later_b}: an instance of /b was kept by the edit of /a");
    }
}

/// flatten.rs freeze_sources: a copy of /a [2,6) is frozen only when an
/// output edit of /a overlaps it. An edit of /b at offset 0 does not.
#[test]
fn zz_copy_not_frozen_by_an_edit_of_another_file() {
    let (one, _, t0) = set(
        &[("/a", b"0123456789"), ("/b", b"zz"), ("/c", b"C")],
        vec![edit(1, 0, 1, vec![lit(b"Q")]), edit(2, 0, 1, vec![copy(0, 2, 6)])],
    );
    one.validate().unwrap();
    let f1 = settle_to_flat(&one, 1, &t0).unwrap();
    f1.validate().unwrap();
    let built = build_flat(&f1, &t0).unwrap();
    let fc = built.overlay.files.iter().find(|f| f.path == b"/c").unwrap();
    let post = &built.blobs.iter().find(|(d, _)| *d == fc.post.content).unwrap().1;
    let paths: Vec<_> = f1.files.iter().map(|f| String::from_utf8_lossy(&f.path).into_owned()).collect();
    let c = file_of(&f1, b"/c");
    let e = f1.edits.iter().find(|e| e.file == c).unwrap();
    eprintln!("files {paths:?} /c post {:?} pieces {:?}", String::from_utf8_lossy(post), e.pieces);
    assert_eq!(post.as_slice(), b"2345");
    let a = file_of(&f1, b"/a");
    assert_eq!(e.pieces, vec![copy(a, 2, 6)], "the copy was written out");
}
