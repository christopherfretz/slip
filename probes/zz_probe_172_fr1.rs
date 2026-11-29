//! Reviewer probes (WP-172 FR1 re-check), not for commit.
use slip_model::Digest;
use slip_model::digests::SCHEME;
use slip_model::keys::{Key, KeyKind, Name, Parent};
use slip_model::owned_lists::{OwnedList, Space, decode};
use slip_model::wire::Encoder;

fn raw(space: &Key) -> Vec<u8> {
    let mut e = Encoder::new();
    e.uv(1).uv(SCHEME).bytes(b"/src/a.cpp").count(1);
    space.encode(&mut e);
    e.bool(true).count(0).count(0);
    e.as_bytes().to_vec()
}

#[test]
fn zz_reader_space_rows() {
    let cases: Vec<(&str, Key)> = vec![
        ("disc", Key { kind: KeyKind::Namespace, parent: Parent::Root, name: Name::Identifier(b"ns".to_vec()), disc: Some(Digest([7; 32])) }),
        ("ctor", Key { kind: KeyKind::Namespace, parent: Parent::Root, name: Name::Constructor, disc: None }),
        ("unnamed_by", Key { kind: KeyKind::Namespace, parent: Parent::Root, name: Name::UnnamedBy(Box::new(Name::Identifier(b"x".to_vec()))), disc: None }),
        ("anon", Key { kind: KeyKind::Namespace, parent: Parent::Root, name: Name::Anonymous, disc: None }),
        ("ident", Key { kind: KeyKind::Namespace, parent: Parent::Root, name: Name::Identifier(b"ns".to_vec()), disc: None }),
        ("class", Key { kind: KeyKind::Class, parent: Parent::Root, name: Name::Identifier(b"ns".to_vec()), disc: None }),
    ];
    for (l, k) in cases {
        let r = decode(&raw(&k));
        let li = OwnedList { scheme: SCHEME, file: b"/src/a.cpp".to_vec(), spaces: vec![Space { space: k, opened: true, wide: vec![], local: vec![] }] };
        eprintln!("ZZ {l}: decode={:?} validate={:?}", r.map(|_| "ok").map_err(|e| (e.kind, e.offset, e.what)), li.validate());
    }
}
