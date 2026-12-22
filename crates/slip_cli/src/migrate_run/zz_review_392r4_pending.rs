//! Review probe (round 4): the post-image side of the half-open overlap in
//! `Group::touched` (`pre || a < b` with `pre == false`), which no landed
//! test reaches.
use super::*;
use slip_model::overlay::{Content, OverlayFile, OverlaySpan};

fn span(pre: (u64, u64), post: (u64, u64)) -> OverlaySpan {
    OverlaySpan { pre_lo: pre.0, pre_hi: pre.1, post_lo: post.0, post_hi: post.1 }
}

/// A skipped post group whose definition (post 0..10) holds a deletion
/// (pre 4..6 -> post 4..4) and a replacement (pre 9..10 -> post 7..8).
/// On the post side the empty deletion span is not an overlap, so the
/// group's source is the replacement. If the post side counted the empty
/// span (`pre || a < b` -> `pre || true`), the source becomes Missing.
#[test]
fn zz_post_group_source_ignores_an_empty_post_span_inside_its_input() {
    let after = Group {
        directive: (b"/a.h".to_vec(), 18, 30),
        line: 3,
        column: 1,
        causes: vec!["skipped".into()],
        definitions: vec![(b"/a.h".to_vec(), 0, 10)],
        unknown: false,
    };
    let overlay = Overlay {
        edits: Digest([3; 32]),
        files: vec![OverlayFile {
            path: b"/a.h".to_vec(),
            pre: Content { size: 80, content: Digest([1; 32]) },
            post: Content { size: 78, content: Digest([2; 32]) },
            spans: vec![span((4, 6), (4, 4)), span((9, 10), (7, 8))],
        }],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    let mut out = Comparison::default();
    out.observe(Digest([2; 32]), &overlay, &[], 0, &[after], false);
    assert!(out.carried.is_empty() && out.restored.is_empty());
    assert_eq!(out.issues.len(), 1);
    assert_eq!(out.issues[0].source, Source::Pending { file: 0, lo: 7, hi: 8 });
}
