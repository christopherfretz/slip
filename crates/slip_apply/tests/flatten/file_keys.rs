//! File identity in flat records when offsets coincide or reverse the file order.
use super::{exempt, refusal, seen};
use crate::common::{copy, edit, key_id, lit, set};
use crate::{apply_map, make_insert};
use slip_apply::flatten::{flatten, settle_to_flat};
use slip_model::edits::{Place, Side, TokenRange};

fn check_claims(a: (u64, u64), b: (u64, u64)) {
    let (mut one, _, t0) = set(
        &[("/a", b"abcdefgh"), ("/b", b"abcdefgh")],
        vec![edit(0, 6, 7, vec![lit(b"G")]), edit(1, 6, 7, vec![lit(b"G")])],
    );
    let claims = [
        exempt(4, Place { file: 0, lo: a.0, hi: a.1 }, false),
        exempt(4, Place { file: 1, lo: b.0, hi: b.1 }, false),
    ];
    one.changed.extend_from_slice(&claims);
    one.validate().unwrap();
    let flat = settle_to_flat(&one, 1, &t0).unwrap();
    flat.validate().unwrap();
    assert_eq!(flat.files, one.files);
    assert_eq!(flat.changed, claims);
}

#[test]
fn wp464_equal_claims_in_two_files_stay_two() {
    check_claims((2, 4), (2, 4));
}

#[test]
fn wp464_claims_of_one_key_sort_by_file_first() {
    check_claims((4, 5), (1, 2));
}

#[test]
fn wp464_new_cancelled_rows_in_file_order_across_files() {
    let base = b"a b c d e";
    let (mut one, _, t0) = set(
        &[("/a", base), ("/b", base)],
        vec![edit(0, 0, 1, vec![lit(b"a")]), edit(1, 0, 1, vec![lit(b"a")])],
    );
    one.edits.clear();
    for (file, at, text, k) in [(0, 8, b"XY", 8), (1, 2, b"PQ", 9)] {
        let token = TokenRange { lo: at, hi: at + 1 };
        let mut insert = make_insert(file, at, Side::Before, 0, token, vec![lit(text)]);
        insert.subjects = vec![key_id(k)];
        insert.first = vec![key_id(k)];
        one.insertions.edits.push(insert);
    }
    one.validate().unwrap();
    let first = settle_to_flat(&one, 1, &t0).unwrap();
    let image = apply_map(&first, &t0);
    let a = &image[b"/a".as_slice()];
    let b = &image[b"/b".as_slice()];
    // Delete each insertion whole, including any padding chosen at settlement.
    let delete = |file, at, text: &[u8]| {
        let len = (text.len() - base.len()) as u64;
        edit(file, at, at + len, vec![])
    };
    let (mut two, _, _) = set(&[("/a", a), ("/b", b)], vec![delete(0, 8, a), delete(1, 2, b)]);
    two.round = 2;
    two.validate().unwrap();
    let flat = flatten(&first, &two, 2, &t0).unwrap();
    flat.validate().unwrap();
    let rows = &flat.flat.as_ref().unwrap().cancelled;
    let paths: Vec<_> = rows
        .iter()
        .map(|row| flat.files[usize::try_from(row.origins[0].file).unwrap()].path.as_slice())
        .collect();
    assert_eq!(paths, [b"/a", b"/b"]);
}

#[test]
fn wp464_instance_is_not_kept_by_an_edit_of_another_file() {
    for later_b in [true, false] {
        let (mut one, _, t0) = set(
            &[("/a", b"abcdefghij"), ("/b", b"abcdefghij")],
            vec![edit(0, 0, 1, vec![lit(b"x")]), edit(1, 0, 1, vec![lit(b"x")])],
        );
        one.edits.truncate(1);
        one.files.truncate(1);
        one.validate().unwrap();
        let first = settle_to_flat(&one, 1, &t0).unwrap();
        let (mut two, _, _) = set(
            &[("/a", b"xbcdefghij"), ("/b", b"abcdefghij")],
            vec![edit(0, 0, 10, vec![lit(b"Y")]), edit(1, 6, 7, vec![lit(b"G")])],
        );
        // With a later edit, /b remains in the output even without the instance.
        if !later_b {
            two.edits.truncate(1);
        }
        two.round = 2;
        two.refusals.push(refusal(1, 2, 4));
        two.instances.push(seen(7, Place { file: 1, lo: 2, hi: 4 }));
        two.validate().unwrap();
        let flat = flatten(&first, &two, 2, &t0).unwrap();
        flat.validate().unwrap();
        assert!(flat.refusals.is_empty());
        assert!(flat.instances.is_empty(), "later edit of /b = {later_b}");
    }
}

#[test]
fn wp464_copy_not_frozen_by_an_edit_of_another_file() {
    let (one, _, t0) = set(
        &[("/a", b"0123456789"), ("/b", b"zz"), ("/c", b"C")],
        vec![edit(1, 0, 1, vec![lit(b"Q")]), edit(2, 0, 1, vec![copy(0, 2, 6)])],
    );
    let flat = settle_to_flat(&one, 1, &t0).unwrap();
    flat.validate().unwrap();
    assert_eq!(apply_map(&flat, &t0)[b"/c".as_slice()], b"2345");
    assert_eq!(flat.files, one.files);
    let dest = flat.edits.iter().find(|e| e.file == 2).unwrap();
    assert_eq!(dest.pieces, [copy(0, 2, 6)]);
}
