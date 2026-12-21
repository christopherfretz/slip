//! WP-464. The corpus I4 check composes flatten(F(0), ES) for the final
//! edit set. An accepted set may hold only admitted residue (spec/migrate.md
//! §8.3: "A residue-only accepted set still produces an identity overlay").

mod common;

use common::{edit, id_of, key_id, lit, set};
use slip_apply::build;
use slip_apply::flatten::{assert_i4, build_flat, flatten, post_file_refs};
use slip_model::edits::{Place, Reason, Side};
use slip_model::editset::{Cause, EditSet, FlatSet, InsertRefusal, Refusal, SetInsertions};
use slip_model::overlay::ResidueSite;

fn f0(like: &EditSet) -> EditSet {
    let mut s = like.clone();
    s.round = 0;
    s.files.clear();
    s.edits.clear();
    s.refusals.clear();
    s.insertions = SetInsertions::default();
    s.residue.clear();
    s.basis = slip_model::editset::basis_id(&[]);
    s.flat = Some(FlatSet::default());
    s
}

fn residue_set(with_edit: bool) -> (EditSet, common::Mem) {
    let (mut set, _, files) = set(
        &[("/a", b"old"), ("/b", b"held")],
        vec![edit(0, 0, 3, vec![lit(b"new")]), edit(1, 0, 4, vec![lit(b"held")])],
    );
    set.edits.pop();
    let b = 1;
    set.refusals.push(Refusal {
        cause: Cause::SiteRefused,
        file: Some(b),
        lo: 0,
        hi: 4,
        reason: Reason::MacroBody,
        subject: None,
        display: None,
        macro_site: None,
        other: None,
        observers: 1,
        first: vec![key_id(2)],
    });
    set.residue.push(ResidueSite {
        path: b"/b".to_vec(),
        lo: 0,
        hi: 4,
        expected_entities: vec![key_id(1)],
        reasons: vec!["macro_body".to_owned()],
        observers: vec![key_id(2)],
    });
    if !with_edit {
        set.edits.clear();
        set.files.remove(0);
        set.refusals[0].file = Some(0);
    }
    set.validate().unwrap();
    (set, files)
}

#[test]
fn m4_residue_only_set_through_corpus_i4_path() {
    let (es, files) = residue_set(false);
    let built = build(&es, id_of(&es), &files).unwrap();
    let base = f0(&es);
    let flat = flatten(&base, &es, 1, &files).unwrap();
    assert_i4(&base, &es, &flat, &files).unwrap();
    let rebuilt = build_flat(&flat, &files).unwrap();
    assert_eq!(rebuilt.overlay.files, built.overlay.files);
    assert_eq!(rebuilt.overlay.residue, es.residue);
    assert_eq!(rebuilt.blobs, built.blobs);
    assert_eq!(flat.refusals, es.refusals);
}

#[test]
fn m4_residue_kept_beside_edits() {
    let (es, files) = residue_set(true);
    let base = f0(&es);
    let flat = flatten(&base, &es, 1, &files).unwrap();
    assert_eq!(flat.residue, es.residue);
    assert_eq!(flat.refusals, es.refusals);
    let built = build(&es, id_of(&es), &files).unwrap();
    let rebuilt = build_flat(&flat, &files).unwrap();
    assert_eq!(rebuilt.overlay.files, built.overlay.files);
    assert_eq!(rebuilt.blobs, built.blobs);
}

#[test]
fn m4_later_write_keeps_earlier_residue() {
    let (es, files) = residue_set(false);
    let first = flatten(&f0(&es), &es, 1, &files).unwrap();
    let (mut second, _, _) = set(
        &[("/a", b"old"), ("/b", b"held")],
        vec![edit(0, 0, 3, vec![lit(b"new")]), edit(1, 0, 4, vec![lit(b"released")])],
    );
    second.round = 2;
    let flat = flatten(&first, &second, 2, &files).unwrap();
    assert_i4(&first, &second, &flat, &files).unwrap();
    assert_eq!(flat.residue, es.residue);
    let mut expected = es.refusals;
    expected[0].file = Some(1);
    assert_eq!(flat.refusals, expected);
    let built = build_flat(&flat, &files).unwrap();
    assert_eq!(built.overlay.residue, es.residue);
    assert!(built.blobs.iter().any(|(_, b)| b == b"released"));
}

#[test]
fn m4_project_repeated_residue_across_a_length_change() {
    let (mut es, mut files) = residue_set(false);
    files.0.insert(b"/b".to_vec(), b"xheld".to_vec());
    let (mut first, _, _) = set(&[("/b", b"xheld")], vec![edit(0, 0, 1, vec![lit(b"prefix")])]);
    first.residue = es.residue.clone();
    first.residue[0].lo = 1;
    first.residue[0].hi = 5;
    first.refusals = es.refusals.clone();
    first.refusals[0].lo = 1;
    first.refusals[0].hi = 5;
    let base = flatten(&f0(&first), &first, 1, &files).unwrap();
    es.round = 2;
    es.files = post_file_refs(&base, &files).unwrap();
    es.residue[0].lo = 6;
    es.residue[0].hi = 10;
    es.residue[0].observers = vec![key_id(3)];
    es.residue[0].reasons = vec!["pasted".to_owned()];
    es.refusals[0].reason = Reason::Pasted;
    es.refusals[0].lo = 6;
    es.refusals[0].hi = 10;
    es.refusals[0].first = vec![key_id(3)];
    let flat = flatten(&base, &es, 2, &files).unwrap();
    assert_i4(&base, &es, &flat, &files).unwrap();
    assert_eq!(flat.refusals.len(), 1);
    assert_eq!((flat.refusals[0].lo, flat.refusals[0].hi), (1, 5));
    first.residue[0].observers.push(key_id(3));
    first.residue[0].reasons.push("pasted".to_owned());
    assert_eq!(flat.residue, first.residue);
    assert_eq!(build_flat(&flat, &files).unwrap().overlay.residue, first.residue);
}

#[test]
fn m4_insertion_residue_inside_new_text_anchors_at_original_start() {
    let (mut es, files) = residue_set(false);
    let (first, _, _) = set(&[("/b", b"held")], vec![edit(0, 1, 2, vec![lit(b"extended")])]);
    let base = flatten(&f0(&first), &first, 1, &files).unwrap();
    es.round = 2;
    es.files = post_file_refs(&base, &files).unwrap();
    es.residue[0].lo = 7;
    es.residue[0].hi = 7;
    es.refusals.clear();
    es.insertions.refusals.push(InsertRefusal {
        cause: Cause::SiteRefused,
        file: 0,
        at: 7,
        side: Side::Before,
        rank: 2,
        reason: Reason::MacroBody,
        subject: None,
        display: None,
        macro_site: None,
        other: None,
        other_insert: None,
        observers: 1,
        first: vec![key_id(2)],
    });
    let flat = flatten(&base, &es, 2, &files).unwrap();
    assert_i4(&base, &es, &flat, &files).unwrap();
    let mut expected = es.residue.clone();
    expected[0].lo = 1;
    expected[0].hi = 1;
    let mut refusals = es.insertions.refusals.clone();
    refusals[0].at = 1;
    assert_eq!(flat.residue, expected);
    assert_eq!(flat.insertions.refusals, refusals);
    assert_eq!(build_flat(&flat, &files).unwrap().overlay.residue, expected);

    // Two independently admitted insertion sites can collapse onto the
    // same original point and the same §6 refusal key. Keep both reasons.
    let mut other = es.insertions.refusals[0].clone();
    other.at = 8;
    other.reason = Reason::Pasted;
    es.insertions.refusals.push(other);
    let mut site = es.residue[0].clone();
    site.lo = 8;
    site.hi = 8;
    site.reasons = vec!["pasted".to_owned()];
    es.residue.push(site);
    let joined = flatten(&base, &es, 2, &files).unwrap();
    assert_eq!(joined.insertions.refusals.len(), 1);
    assert_eq!(joined.residue.len(), 1);
    assert_eq!(joined.residue[0].reasons, ["macro_body", "pasted"]);
    assert_eq!(build_flat(&joined, &files).unwrap().overlay.residue, joined.residue);
}

#[test]
fn m4_residue_excludes_adjacent_deletions() {
    let (mut es, _) = residue_set(false);
    let (first, _, files) =
        set(&[("/b", b"[held]")], vec![edit(0, 0, 1, vec![]), edit(0, 5, 6, vec![])]);
    let base = flatten(&f0(&first), &first, 1, &files).unwrap();
    es.round = 2;
    let flat = flatten(&base, &es, 2, &files).unwrap();
    assert_i4(&base, &es, &flat, &files).unwrap();
    assert_eq!((flat.residue[0].lo, flat.residue[0].hi), (1, 5));
    assert_eq!((flat.refusals[0].lo, flat.refusals[0].hi), (1, 5));
    assert_eq!(build_flat(&flat, &files).unwrap().overlay.residue, flat.residue);
}

/// Replace the `e` in `held`. The input of pass two is `hextendedld`,
/// whose [1,9) came from [1,2) and whose [9,11) came from [2,4).
fn expanded() -> (EditSet, EditSet, common::Mem) {
    let (mut next, files) = residue_set(false);
    let (first, _, _) = set(&[("/b", b"held")], vec![edit(0, 1, 2, vec![lit(b"extended")])]);
    let base = flatten(&f0(&first), &first, 1, &files).unwrap();
    next.round = 2;
    next.files = post_file_refs(&base, &files).unwrap();
    (base, next, files)
}

fn checked(base: &EditSet, next: &EditSet, files: &common::Mem) -> EditSet {
    next.validate().unwrap();
    let flat = flatten(base, next, 2, files).unwrap();
    assert_i4(base, next, &flat, files).unwrap();
    assert_eq!(build_flat(&flat, files).unwrap().overlay.residue, flat.residue);
    flat
}

#[test]
fn m4_residue_range_ending_in_new_text_takes_the_whole_pre_image() {
    let (base, mut next, files) = expanded();
    for ((lo, hi), original) in [
        ((0, 3), (0, 2)),
        ((0, 1), (0, 1)),
        ((1, 9), (1, 2)),
        ((3, 7), (1, 2)),
        ((8, 10), (1, 3)),
        ((9, 11), (2, 4)),
        ((10, 11), (3, 4)),
    ] {
        (next.residue[0].lo, next.residue[0].hi) = (lo, hi);
        (next.refusals[0].lo, next.refusals[0].hi) = (lo, hi);
        let flat = checked(&base, &next, &files);
        let [site] = flat.residue.as_slice() else { panic!("expected one site") };
        let [refusal] = flat.refusals.as_slice() else { panic!("expected one refusal") };
        assert_eq!((site.lo, site.hi), original, "site [{lo},{hi})");
        assert_eq!((refusal.lo, refusal.hi), original, "refusal [{lo},{hi})");
    }
}

#[test]
fn m4_contested_refusal_other_range_maps_to_t0() {
    let (base, mut next, files) = expanded();
    let r = &mut next.refusals[0];
    r.cause = Cause::Contested;
    r.reason = Reason::None;
    r.hi = 1;
    r.other = Some(Place { file: 0, lo: 9, hi: 11 });
    next.residue[0].hi = 1;
    next.residue[0].reasons = vec!["contested".into()];
    let flat = checked(&base, &next, &files);
    assert_eq!(flat.refusals[0].other, Some(Place { file: 0, lo: 2, hi: 4 }));
}

fn contested_insert(file: u64, at: u64, other: Place) -> InsertRefusal {
    InsertRefusal {
        cause: Cause::Contested,
        file,
        at,
        side: Side::Before,
        rank: 0,
        reason: Reason::None,
        subject: None,
        display: None,
        macro_site: None,
        other: Some(other),
        other_insert: None,
        observers: 1,
        first: vec![key_id(2)],
    }
}

#[test]
fn m4_contested_insert_refusal_other_range_maps_to_t0() {
    let (base, mut next, files) = expanded();
    next.refusals.clear();
    next.insertions.refusals.push(contested_insert(0, 0, Place { file: 0, lo: 9, hi: 11 }));
    next.residue[0].hi = 0;
    next.residue[0].reasons = vec!["contested".into()];
    let flat = checked(&base, &next, &files);
    assert_eq!(flat.insertions.refusals[0].other, Some(Place { file: 0, lo: 2, hi: 4 }));
}

#[test]
fn m4_repeated_residue_unions_expected_entities() {
    let (mut first, files) = residue_set(false);
    for (earlier, later) in [(vec![1], vec![4]), (vec![4], vec![1, 4])] {
        first.residue[0].expected_entities = earlier.into_iter().map(key_id).collect();
        let base = flatten(&f0(&first), &first, 1, &files).unwrap();
        let mut next = first.clone();
        next.round = 2;
        next.residue[0].expected_entities = later.into_iter().map(key_id).collect();
        let flat = checked(&base, &next, &files);
        assert_eq!(flat.refusals, first.refusals);
        let [site] = flat.residue.as_slice() else { panic!("expected one site") };
        assert_eq!(site.expected_entities, [key_id(1), key_id(4)]);
    }
}

/// Incoming /b is file zero in its own table but file one in the union.
/// In both passes a point and a range share the same start. Each pair
/// stays distinct, and both refusal tables must be sorted again.
#[test]
fn m4_residue_remaps_files_and_orders_distinct_sites_across_passes() {
    let (mut first, _, mut files) = set(
        &[("/a", b"ab"), ("/c", b"held")],
        vec![edit(0, 0, 1, vec![lit(b"wide")]), edit(1, 0, 4, vec![lit(b"held")])],
    );
    first.edits.pop();
    let (mut next, _) = residue_set(false);
    next.insertions.refusals.push(contested_insert(0, 0, Place { file: 0, lo: 2, hi: 4 }));
    let mut point = next.residue[0].clone();
    point.hi = 0;
    point.reasons = vec!["contested".into()];
    next.residue.insert(0, point);
    first.refusals = next.refusals.clone();
    first.refusals[0].file = Some(1);
    first.insertions.refusals.push(contested_insert(1, 0, Place { file: 1, lo: 2, hi: 4 }));
    first.residue = next.residue.clone();
    for site in &mut first.residue {
        site.path = b"/c".to_vec();
    }
    first.validate().unwrap();
    files.0.insert(b"/b".to_vec(), b"held".to_vec());
    let base = flatten(&f0(&first), &first, 1, &files).unwrap();
    next.round = 2;
    let flat = checked(&base, &next, &files);
    assert_eq!(flat.residue, [next.residue, first.residue].concat());
    assert_eq!(flat.refusals.iter().map(|r| r.file).collect::<Vec<_>>(), [Some(1), Some(2)]);
    let want: Vec<_> =
        (1..=2).map(|file| contested_insert(file, 0, Place { file, lo: 2, hi: 4 })).collect();
    assert_eq!(flat.insertions.refusals, want);
}

/// The second replacement ends both /b ranges. After projection the
/// first two rows differ only by path, the last two only by start.
#[test]
fn m4_residue_uses_the_last_intersection_in_its_own_file() {
    let (first, _, mut files) = set(
        &[("/b", b"held")],
        vec![edit(0, 1, 2, vec![lit(b"extended")]), edit(0, 3, 4, vec![lit(b"pair")])],
    );
    files.0.insert(b"/a".to_vec(), b"abcd".to_vec());
    let base = flatten(&f0(&first), &first, 1, &files).unwrap();
    let (mut next, _, _) = set(
        &[("/a", b"abcd"), ("/b", b"hextendedlpair")],
        vec![edit(0, 0, 1, vec![lit(b"a")]), edit(1, 0, 1, vec![lit(b"h")])],
    );
    next.edits.clear();
    next.round = 2;
    let (template, _) = residue_set(false);
    for (file, lo, hi) in [(0, 2, 4), (1, 9, 12), (1, 10, 13)] {
        next.refusals.push(Refusal { file: Some(file), lo, hi, ..template.refusals[0].clone() });
        next.residue.push(ResidueSite {
            path: next.files[file as usize].path.clone(),
            lo,
            hi,
            ..template.residue[0].clone()
        });
    }
    let flat = checked(&base, &next, &files);
    let sites: Vec<_> = flat.residue.iter().map(|s| (s.path.as_slice(), s.lo, s.hi)).collect();
    assert_eq!(sites, [(b"/a".as_slice(), 2, 4), (b"/b", 2, 4), (b"/b", 3, 4)]);
    let refusals: Vec<_> = flat.refusals.iter().map(|r| (r.file, r.lo, r.hi)).collect();
    assert_eq!(refusals, [(Some(0), 2, 4), (Some(1), 2, 4), (Some(1), 3, 4)]);
}

/// Site identity and refusal identity are different. Projected ranges
/// can share a location with a different cause, or points with a
/// different insertion rank, without losing either supporting record.
#[test]
fn m4_one_residue_site_keeps_distinct_refusal_keys() {
    let (base, mut next, files) = expanded();
    next.refusals[0].lo = 2;
    next.refusals[0].hi = 3;
    next.refusals.push(Refusal {
        cause: Cause::Divergent,
        reason: Reason::None,
        lo: 4,
        hi: 5,
        ..next.refusals[0].clone()
    });
    let peer = Place { file: 0, lo: 9, hi: 11 };
    let mut second = contested_insert(0, 7, peer);
    second.rank = 1;
    next.insertions.refusals = vec![contested_insert(0, 6, peer), second];
    let template = next.residue.pop().unwrap();
    for (lo, hi, reason) in
        [(2, 3, "macro_body"), (4, 5, "divergent"), (6, 6, "contested"), (7, 7, "contested")]
    {
        next.residue.push(ResidueSite { lo, hi, reasons: vec![reason.into()], ..template.clone() });
    }
    let flat = checked(&base, &next, &files);
    assert_eq!(flat.residue.len(), 2);
    assert_eq!(flat.residue[0].reasons, ["contested"]);
    assert_eq!(flat.residue[1].reasons, ["divergent", "macro_body"]);
    let ranges: Vec<_> = flat.refusals.iter().map(|r| (r.lo, r.hi, r.cause)).collect();
    assert_eq!(ranges, [(1, 2, Cause::SiteRefused), (1, 2, Cause::Divergent)]);
    let points: Vec<_> = flat.insertions.refusals.iter().map(|r| (r.at, r.rank)).collect();
    assert_eq!(points, [(1, 0), (1, 1)]);
}

#[test]
fn m4_unadmitted_refusal_is_only_in_the_pass() {
    let (mut pass, files) = residue_set(true);
    pass.residue.clear();
    pass.validate().unwrap();
    let base = f0(&pass);
    let direct = slip_apply::flatten::settle_to_flat(&pass, 1, &files).unwrap();
    let via_empty = flatten(&base, &pass, 1, &files).unwrap();
    assert_i4(&base, &pass, &via_empty, &files).unwrap();
    assert_eq!(pass.refusals.len(), 1);
    assert!(direct.refusals.is_empty());
    assert_eq!(direct, via_empty);
}

#[test]
fn m4_unadmitted_then_admitted_does_not_abort() {
    let (mut pass, files) = residue_set(true);
    pass.residue.clear();
    pass.refusals[0].hi = 1;
    pass.validate().unwrap();
    let base = slip_apply::flatten::settle_to_flat(&pass, 1, &files).unwrap();
    let (mut next, _) = residue_set(false);
    next.round = 2;
    let out = checked(&base, &next, &files);
    assert_eq!(out.refusals.len(), 1);
    assert_eq!(out.refusals[0].hi, 4);
}

#[test]
fn m4_other_insert_requires_a_group_refusal_which_cannot_be_admitted() {
    use slip_model::editset::InsertSite;
    let (mut pass, files) = residue_set(true);
    pass.refusals.clear();
    pass.residue[0].hi = 0;
    let mut r = contested_insert(1, 0, Place { file: 0, lo: 0, hi: 1 });
    r.other = None;
    r.other_insert = Some(InsertSite { file: 0, at: 1, side: Side::After, rank: 1 });
    pass.insertions.refusals.push(r);
    assert!(pass.validate().is_err(), "other_insert must be with_group");
    pass.insertions.refusals[0].cause = Cause::WithGroup;
    assert!(pass.validate().is_err(), "with_group cannot support residue");
    pass.residue.clear();
    pass.validate().unwrap();
    let flat = flatten(&f0(&pass), &pass, 1, &files).unwrap();
    assert!(flat.insertions.refusals.is_empty());
}

#[test]
fn m4_equal_refusal_retains_first_witness_and_unions_residue() {
    let (first, files) = residue_set(false);
    let base = flatten(&f0(&first), &first, 1, &files).unwrap();
    let mut next = first.clone();
    next.round = 2;
    next.refusals[0].first = vec![key_id(3)];
    next.residue[0].observers = vec![key_id(3)];
    let flat = checked(&base, &next, &files);
    assert_eq!(flat.refusals, first.refusals);
    assert_eq!(flat.residue[0].observers, vec![key_id(2), key_id(3)]);
}

#[test]
fn m4_copy_does_not_duplicate_the_residue_permission() {
    use slip_model::edits::Piece;
    let (pass, files) = residue_set(false);
    let base = flatten(&f0(&pass), &pass, 1, &files).unwrap();
    let (next, _, _) = set(
        &[("/a", b"old"), ("/b", b"held")],
        vec![edit(0, 0, 3, vec![Piece::Copy(Place { file: 1, lo: 0, hi: 4 })])],
    );
    let flat = checked(&base, &next, &files);
    assert_eq!(flat.residue, pass.residue);
    assert_eq!(flat.refusals.len(), 1);
    assert_eq!(flat.refusals[0].file, flat.file_index(b"/b"));
}
