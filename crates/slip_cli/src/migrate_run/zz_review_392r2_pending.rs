//! Review probes (round 2): the vanished-group arm of `Comparison::observe`
//! must charge each touched pre-image group that leaves the skipped set,
//! with the edit actually applied to its pre-image input.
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

fn overlay(spans: Vec<OverlaySpan>, post_size: u64) -> Overlay {
    Overlay {
        edits: Digest([3; 32]),
        files: vec![OverlayFile {
            path: b"/a.h".to_vec(),
            pre: Content { size: 80, content: Digest([1; 32]) },
            post: Content { size: post_size, content: Digest([2; 32]) },
            spans,
        }],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    }
}

fn span(pre_lo: u64, pre_hi: u64, post_lo: u64, post_hi: u64) -> OverlaySpan {
    OverlaySpan { pre_lo, pre_hi, post_lo, post_hi }
}

// Two skipped groups read the same owned definition (0..12). A same-length
// edit inside it makes the first group vanish from the post skipped set,
// while the second stays (and is itself judged, not carried). Both groups
// must be charged: the vanished one must not be "accounted" by the other
// group merely because the other group's charge is the same edit.
#[test]
fn zz_vanished_group_is_not_accounted_by_another_group_charged_with_the_same_edit() {
    let reader = Digest([2; 32]);
    let vanished = group((20, 32), (0, 12), 3);
    let stays = group((44, 52), (0, 12), 5);
    let pre = [vanished, stays.clone()];
    let image = overlay(vec![span(8, 10, 8, 10)], 80);
    let mut out = Comparison::default();
    out.observe(reader, &image, &pre, 2, std::slice::from_ref(&stays), true);
    assert!(out.carried.is_empty(), "the edited group is judged, not carried");
    assert_eq!(out.issues.len(), 2, "each touched group keeps its own row");
    assert!(
        out.issues.iter().all(|i| matches!(i.source, Source::Pending { file: 0, lo: 8, hi: 10 }))
    );
    assert!(out.restored.is_empty());
}

// A long rewrite earlier in the file (pre 2..4 -> post 2..40) shifts the
// post image; the edit that actually touches the vanished group's
// definition is pre 44..46 -> post 80..82. The charge must name that edit,
// found on the pre-image side, not a post-coordinate reading of the old
// group's pre-image ranges (which meets no edit and reads Missing).
#[test]
fn zz_vanished_group_is_charged_with_its_pre_image_edit_after_a_shift() {
    let reader = Digest([2; 32]);
    let vanished = group((60, 70), (40, 50), 3);
    let image = overlay(vec![span(2, 4, 2, 40), span(44, 46, 80, 82)], 116);
    let mut out = Comparison::default();
    out.observe(reader, &image, std::slice::from_ref(&vanished), 1, &[], false);
    assert!(out.carried.is_empty() && out.restored.is_empty());
    assert_eq!(out.issues.len(), 1);
    assert!(
        matches!(out.issues[0].source, Source::Pending { file: 0, lo: 80, hi: 82 }),
        "charged with the edit that met the group: {:?}",
        out.issues[0].source
    );
}
