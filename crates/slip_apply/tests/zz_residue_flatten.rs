//! Review probe: the corpus I4 check composes flatten(F(0), ES) for the final
//! edit set. An accepted set may hold only admitted residue (spec/migrate.md
//! §8.3: "A residue-only accepted set still produces an identity overlay").

mod common;

use common::{edit, id_of, key_id, lit, set};
use slip_apply::build;
use slip_apply::flatten::{build_flat, flatten};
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
fn zz_residue_only_set_through_corpus_i4_path() {
    let (es, files) = residue_set(false);
    // The ordinary overlay is built (identity overlay with residue).
    let built = build(&es, id_of(&es), &files).unwrap();
    assert_eq!(built.overlay.residue, es.residue);
    let base = f0(&es);
    base.validate().unwrap();
    let flat = flatten(&base, &es, 1, &files);
    eprintln!("flatten(F0, residue-only ES) = {:?}", flat.as_ref().map(|f| (f.edits.len(), f.residue.len(), f.refusals.len())));
    let flat = flat.expect("flatten of a residue-only set");
    let b = build_flat(&flat, &files);
    eprintln!("build_flat(F1) = {:?}", b.as_ref().map(|b| b.overlay.residue.len()).map_err(|e| format!("{e:?}")));
    assert!(b.is_ok(), "the corpus I4 check would abort the run: {:?}", b.err());
}

#[test]
fn zz_residue_kept_in_flat_set() {
    let (es, files) = residue_set(true);
    let base = f0(&es);
    let flat = flatten(&base, &es, 1, &files).unwrap();
    eprintln!("ES residue {} refusals {}; F(1) residue {} refusals {}", es.residue.len(), es.refusals.len(), flat.residue.len(), flat.refusals.len());
    assert_eq!(flat.residue, es.residue, "F(1) drops ES's admitted residue");
}
