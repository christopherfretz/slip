//! WP-464. The corpus I4 check composes flatten(F(0), ES) for the final
//! edit set. An accepted set may hold only admitted residue (spec/migrate.md
//! §8.3: "A residue-only accepted set still produces an identity overlay").

mod common;

use common::{edit, id_of, key_id, lit, set};
use slip_apply::build;
use slip_apply::flatten::{assert_i4, build_flat, flatten, post_file_refs};
use slip_model::edits::Reason;
use slip_model::editset::{Cause, EditSet, FlatSet, Refusal};
use slip_model::overlay::ResidueSite;

fn f0(like: &EditSet) -> EditSet {
    let mut s = like.clone();
    s.round = 0;
    s.files.clear();
    s.edits.clear();
    s.refusals.clear();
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
    use slip_model::edits::Side;
    use slip_model::editset::InsertRefusal;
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
