//! Reviewer probes (WP-172 review), not for commit.
use slip_model::Digest;
use slip_model::digests::SCHEME;
use slip_model::keys::{Key, KeyKind, Name, Parent};
use slip_model::owned_lists::{OwnedList, Space, decode};

fn list_with(space: Key) -> OwnedList {
    OwnedList {
        scheme: SCHEME,
        file: b"/src/a.cpp".to_vec(),
        spaces: vec![Space { space, opened: true, wide: vec![], local: vec![] }],
    }
}

#[test]
fn zz_space_with_disc_is_accepted() {
    let k = Key {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(b"ns".to_vec()),
        disc: Some(Digest([7; 32])),
    };
    let l = list_with(k);
    let v = l.validate();
    let bytes = l.to_bytes();
    let back = decode(&bytes);
    eprintln!("validate={v:?} decode={:?}", back.as_ref().map(|_| "ok"));
    assert!(back.is_err(), "a space with a discriminator decoded: spec/model.md 8.11 row 4 says disc == None");
}

#[test]
fn zz_space_with_operator_name() {
    let k = Key {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Constructor,
        disc: None,
    };
    let l = list_with(k);
    eprintln!("anon validate={:?} decode ok={}", l.validate(), decode(&l.to_bytes()).is_ok());
}
