//! Review probe: a touched pre-image group that disappears from the
//! skipped set must be charged even while another group of the same
//! reader remains.
use super::*;
use slip_model::overlay::{Content, OverlayFile, OverlaySpan};

fn group(directive: (u64, u64), def: (u64, u64), line: u64) -> Group {
    Group {
        directive: (b"/a.h".to_vec(), directive.0, directive.1),
        line,
        column: 1,
        causes: vec!["skipped".into()],
        definitions: vec![(b"/a.h".to_vec(), def.0, def.1)],
        unknown: false,
    }
}

fn image(start: u64, end: u64, len: u64) -> Overlay {
    let content = Content { size: 80, content: Digest([1; 32]) };
    Overlay {
        edits: Digest([3; 32]),
        files: vec![OverlayFile {
            path: b"/a.h".to_vec(),
            pre: content,
            post: Content { size: 80 + len - (end - start), content: Digest([2; 32]) },
            spans: vec![OverlaySpan { pre_lo: start, pre_hi: end, post_lo: start, post_hi: start + len }],
        }],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    }
}

#[test]
fn zz_touched_group_missing_from_post_is_charged_beside_a_surviving_sibling() {
    let reader = Digest([2; 32]);
    let touched = group((20, 32), (0, 12), 3);
    let sibling = group((44, 52), (60, 70), 5);
    let pre = [touched, sibling.clone()];
    // Same-length rewrite inside the first group's definition; the first
    // group is gone from the post skipped set, the sibling remains.
    let mut out = Comparison::default();
    out.observe(reader, &image(8, 10, 2), &pre, 2, std::slice::from_ref(&sibling), true);
    assert_eq!(out.carried.len(), 1, "sibling carried");
    assert_eq!(out.issues.len(), 1, "touched missing group must be charged");
    assert!(matches!(out.issues[0].source, Source::Pending { file: 0, lo: 8, hi: 10 }));
    assert!(out.restored.is_empty());
}
