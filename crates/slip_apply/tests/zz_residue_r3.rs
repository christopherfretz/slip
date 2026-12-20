//! Review probes (round 3): carry_residue pins. Each test states the spec
//! sentence it checks (spec/edits.md, "Admitted residue").

mod common;

use common::{edit, key_id, lit, set};
use slip_apply::flatten::{assert_i4, flatten, post_file_refs};
use slip_model::edits::{Reason, Side};
use slip_model::editset::{Cause, EditSet, FlatSet, InsertRefusal, Refusal};
use slip_model::overlay::ResidueSite;
use slip_model::edits::Place;

fn f0(like: &EditSet) -> EditSet {
    let mut s = like.clone();
    s.round = 0;
    s.files.clear();
    s.edits.clear();
    s.refusals.clear();
    s.residue.clear();
    s.insertions = Default::default();
    s.basis = slip_model::editset::basis_id(&[]);
    s.flat = Some(FlatSet::default());
    s
}

fn refusal(cause: Cause, lo: u64, hi: u64, other: Option<Place>) -> Refusal {
    Refusal {
        cause,
        file: Some(0),
        lo,
        hi,
        reason: if cause == Cause::SiteRefused { Reason::MacroBody } else { Reason::None },
        subject: None,
        display: None,
        macro_site: None,
        other,
        observers: 1,
        first: vec![key_id(2)],
    }
}

fn site(lo: u64, hi: u64, entity: u8, reason: &str) -> ResidueSite {
    ResidueSite {
        path: b"/b".to_vec(),
        lo,
        hi,
        expected_entities: vec![key_id(entity)],
        reasons: vec![reason.to_owned()],
        observers: vec![key_id(2)],
    }
}

/// Pass 1 on /b "held": [1,2) -> "extended", so T1 = "hextendedld"
/// (new text at T1 [1,9), pre-image T0 [1,2); "ld" is T1 [9,11) = T0 [2,4)).
fn pass1() -> (EditSet, common::Mem) {
    let (first, _, files) = set(&[("/b", b"held")], vec![edit(0, 1, 2, vec![lit(b"extended")])]);
    let base = flatten(&f0(&first), &first, 1, &files).unwrap();
    (base, files)
}

fn pass2(base: &EditSet, files: &common::Mem, refusals: Vec<Refusal>, residue: Vec<ResidueSite>) -> EditSet {
    let (mut es, _, _) = set(&[("/b", b"hextendedld")], vec![edit(0, 0, 1, vec![lit(b"h")])]);
    es.edits.clear();
    es.round = 2;
    es.files = post_file_refs(base, files).unwrap();
    es.refusals = refusals;
    es.residue = residue;
    if !es.refusals.is_empty() {
        es.validate().unwrap();
    }
    es
}

/// "A range includes the pre-image of every replacement whose output it
/// intersects": a residue range ENDING inside pass 1's new text.
#[test]
fn zz_residue_range_ending_in_new_text_takes_the_whole_pre_image() {
    let (base, files) = pass1();
    let es = pass2(
        &base,
        &files,
        vec![refusal(Cause::SiteRefused, 0, 3, None)],
        vec![site(0, 3, 1, "macro_body")],
    );
    let flat = flatten(&base, &es, 2, &files).unwrap();
    assert_i4(&base, &es, &flat, &files).unwrap();
    assert_eq!((flat.residue[0].lo, flat.residue[0].hi), (0, 2), "residue end");
    assert_eq!((flat.refusals[0].lo, flat.refusals[0].hi), (0, 2), "refusal end");
}

/// "Map both the site and its refusal to T(0)": a contested refusal's
/// `other` range is part of the refusal record.
#[test]
fn zz_contested_refusal_other_range_maps_to_t0() {
    let (base, files) = pass1();
    let other = Place { file: 0, lo: 9, hi: 11 };
    let es = pass2(
        &base,
        &files,
        vec![refusal(Cause::Contested, 0, 1, Some(other))],
        vec![site(0, 1, 1, "contested")],
    );
    let flat = flatten(&base, &es, 2, &files).unwrap();
    let p = flat.refusals[0].other.expect("other kept");
    assert_eq!((p.lo, p.hi), (2, 4), "other range still in T(1) coordinates");
}

#[test]
fn zz_contested_insert_refusal_other_range_maps_to_t0() {
    let (base, files) = pass1();
    let mut es = pass2(&base, &files, vec![], vec![site(0, 0, 1, "contested")]);
    es.insertions.refusals.push(InsertRefusal {
        cause: Cause::Contested,
        file: 0,
        at: 0,
        side: Side::Before,
        rank: 0,
        reason: Reason::None,
        subject: None,
        display: None,
        macro_site: None,
        other: Some(Place { file: 0, lo: 9, hi: 11 }),
        other_insert: None,
        observers: 1,
        first: vec![key_id(2)],
    });
    es.validate().unwrap();
    let flat = flatten(&base, &es, 2, &files).unwrap();
    let p = flat.insertions.refusals[0].other.expect("other kept");
    assert_eq!((p.lo, p.hi), (2, 4), "other range still in T(1) coordinates");
}

/// "For repeated sites union the expected entities, reasons and observers".
#[test]
fn zz_repeated_residue_unions_expected_entities() {
    let (first, _, files) = set(&[("/b", b"held")], vec![edit(0, 0, 4, vec![lit(b"held")])]);
    let mut first = first;
    first.edits.clear();
    first.refusals = vec![refusal(Cause::SiteRefused, 0, 4, None)];
    first.residue = vec![site(0, 4, 1, "macro_body")];
    first.validate().unwrap();
    let base = flatten(&f0(&first), &first, 1, &files).unwrap();
    let mut es = first.clone();
    es.round = 2;
    es.files = post_file_refs(&base, &files).unwrap();
    es.residue = vec![site(0, 4, 4, "macro_body")];
    let flat = flatten(&base, &es, 2, &files).unwrap();
    assert_eq!(flat.residue.len(), 1);
    assert_eq!(flat.residue[0].expected_entities, vec![key_id(1), key_id(4)]);
}
