//! Accepted migration residue survives standalone apply (`spec/migrate.md` §8.3).

mod common;

use common::{edit, id_of, key_id, lit, set};
use slip_apply::{ApplyError, build};
use slip_model::edits::Reason;
use slip_model::editset::{Cause, Refusal};
use slip_model::hash::content_digest;
use slip_model::overlay::{Overlay, ResidueSite};

#[test]
fn accepted_residue_files_are_bound_to_the_overlay_pre_image() {
    let (mut set, _, mut files) = set(
        &[("/a", b"old"), ("/b", b"held")],
        vec![edit(0, 0, 3, vec![lit(b"new")]), edit(1, 0, 4, vec![lit(b"held")])],
    );
    set.edits.pop();
    set.refusals.push(Refusal {
        cause: Cause::SiteRefused,
        file: Some(1),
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

    let built = build(&set, id_of(&set), &files).unwrap();
    assert_eq!(built.overlay.residue, set.residue);
    assert_eq!(Overlay::from_bytes(&built.overlay.to_bytes()).unwrap(), built.overlay);
    assert_eq!(built.overlay.files.len(), 2);
    assert_ne!(built.overlay.files[0].pre, built.overlay.files[0].post);
    assert_eq!(built.overlay.files[1].pre, built.overlay.files[1].post);
    assert_eq!(built.blobs[1], (content_digest(b"held"), b"held".to_vec()));

    // A residue-only accepted set still produces an identity overlay.
    set.edits.clear();
    set.files.remove(0);
    set.refusals[0].file = Some(0);
    let built = build(&set, id_of(&set), &files).unwrap();
    assert_eq!(built.overlay.residue, set.residue);
    assert_eq!(built.overlay.files.len(), 1);
    assert_eq!(built.overlay.files[0].pre, built.overlay.files[0].post);
    assert!(built.overlay.files[0].spans.is_empty());
    assert!(built.overlay.spellings.is_empty());

    files.0.insert(b"/b".to_vec(), b"stale".to_vec());
    assert_eq!(build(&set, id_of(&set), &files), Err(ApplyError::StaleFile(b"/b".to_vec())));
}
