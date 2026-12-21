//! Construct the same stored image for the CLI and the in-process overlay walk.
use slip_exec::store::{Object, Store};
use slip_model::Digest;
use slip_model::overlay::{Content, Overlay, OverlayFile, OverlaySpan};
use std::path::Path;

pub fn publish(store: &Store, path: &Path, pre: &str, post: &str) -> (Digest, Overlay) {
    let content = |source: &str| Content {
        size: source.len() as u64,
        content: store.publish_blob(source.as_bytes()).unwrap(),
    };
    let overlay = Overlay {
        edits: Digest([1; 32]),
        files: vec![OverlayFile {
            path: path.as_os_str().as_encoded_bytes().to_vec(),
            pre: content(pre),
            post: content(post),
            spans: vec![OverlaySpan {
                pre_lo: 0,
                pre_hi: pre.len() as u64,
                post_lo: 0,
                post_hi: post.len() as u64,
            }],
        }],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    overlay.validate().unwrap();
    let overlay_id = store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap();
    (overlay_id, overlay)
}
