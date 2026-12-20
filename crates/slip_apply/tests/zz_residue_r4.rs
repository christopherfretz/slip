#![allow(unused, clippy::all, clippy::pedantic)]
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

/// An accepted set may hold refusals without admitted residue (validation
/// checks refusals against residue only when residue is present). Does
/// flatten(F(0), ES) keep the record that settle_to_flat(ES) keeps?
#[test]
fn zz_refusal_without_residue_kept_by_flatten() {
    let (mut es, files) = residue_set(true);
    es.residue.clear();
    es.validate().expect("accepted set with an edit and a refusal, no residue");
    let settled = slip_apply::flatten::settle_to_flat(&es, 1, &files).unwrap();
    let base = f0(&es);
    let flat = flatten(&base, &es, 1, &files).unwrap();
    assert_i4(&base, &es, &flat, &files).unwrap();
    eprintln!(
        "es.refusals {} settle_to_flat.refusals {} flatten(F0,ES).refusals {}",
        es.refusals.len(),
        settled.refusals.len(),
        flat.refusals.len()
    );
    assert_eq!(settled.refusals, es.refusals, "settle_to_flat drops the refusal");
    assert_eq!(flat.refusals, es.refusals, "flatten(F0, ES) drops the refusal");
}
