//! Review probe: `in_force` is recomputed over the flat edits of the SAME
//! file only. An edit in another file whose offsets overlap the claim's
//! numbers must not put the claim in force.
#![allow(unused, clippy::all, clippy::pedantic)]

mod common;

use common::{edit, key_id, lit, set};
use slip_apply::flatten::{flatten, post_file_refs, settle_to_flat};
use slip_model::edits::Place;
use slip_model::editset::Exempt;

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

/// Pass 1 claims `/a` [2,4) and edits only `/b` [0,10).
#[test]
fn zz_claim_is_not_in_force_through_an_edit_of_another_file() {
    let (mut one, _, t0) = set(
        &[("/a", b"abcdefgh"), ("/b", b"0123456789")],
        vec![edit(0, 6, 7, vec![lit(b"g")]), edit(1, 0, 10, vec![lit(b"X")])],
    );
    one.edits.remove(0);
    one.changed.push(exempt(4, Place { file: 0, lo: 2, hi: 4 }, false));
    one.validate().unwrap();
    let f1 = settle_to_flat(&one, 1, &t0).unwrap();
    f1.validate().unwrap();
    let a = f1.files.iter().position(|f| f.path == b"/a").unwrap() as u64;
    let c: Vec<_> = f1.changed.iter().map(|c| (c.place, c.in_force)).collect();
    assert_eq!(c, vec![(Place { file: a, lo: 2, hi: 4 }, false)], "settle_to_flat");
}
