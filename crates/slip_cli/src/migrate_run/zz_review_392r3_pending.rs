//! Review probes (round 3): two more clauses of the vanished-group arm of
//! `Comparison::observe` that no landed test reaches.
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

fn span(pre: (u64, u64), post: (u64, u64)) -> OverlaySpan {
    OverlaySpan { pre_lo: pre.0, pre_hi: pre.1, post_lo: post.0, post_hi: post.1 }
}

/// Clause: `projected(image, &old.directive)`. A touched group that stays in
/// the skipped set at its shifted opener is accounted by that post row: one
/// issue, not a second one for the same group.
#[test]
fn zz_touched_group_kept_at_its_shifted_opener_is_charged_once() {
    let reader = Digest([2; 32]);
    let old = group((60, 70), (40, 50), 3);
    // Insert 36 bytes at 2..4, then rewrite 44..46 inside the definition.
    let image = overlay(vec![span((2, 4), (2, 40)), span((44, 46), (80, 82))], 116);
    let post = group((96, 106), (76, 86), 3);
    let mut out = Comparison::default();
    out.observe(reader, &image, std::slice::from_ref(&old), 1, std::slice::from_ref(&post), true);
    assert!(out.carried.is_empty() && out.restored.is_empty());
    assert_eq!(out.issues.len(), 1);
    assert!(matches!(out.issues[0].source, Source::Pending { file: 0, lo: 80, hi: 82 }));
}

/// Clause: `(pre || a < b)` in `Group::touched`. A pure insertion inside a
/// vanished group's definition is an edit of its pre-image input.
#[test]
fn zz_insertion_inside_a_vanished_group_definition_charges_it() {
    let reader = Digest([2; 32]);
    let old = group((20, 32), (0, 12), 3);
    let image = overlay(vec![span((8, 8), (8, 11))], 83);
    let mut out = Comparison::default();
    out.observe(reader, &image, std::slice::from_ref(&old), 1, &[], false);
    assert!(out.carried.is_empty() && out.restored.is_empty());
    assert_eq!(out.issues.len(), 1);
    assert!(matches!(out.issues[0].source, Source::Pending { file: 0, lo: 8, hi: 11 }));
}

/// Clause: `hit.replace(point).is_some_and(|old| old != point)` in
/// `Group::touched`. Two different edits in one vanished group (its opener and
/// its definition) are an ambiguous attribution: Missing, not one of them.
#[test]
fn zz_two_edits_in_one_vanished_group_are_not_charged_to_one_of_them() {
    let reader = Digest([2; 32]);
    let old = group((20, 32), (0, 12), 3);
    let image = overlay(vec![span((8, 10), (8, 10)), span((26, 28), (26, 28))], 80);
    let mut out = Comparison::default();
    out.observe(reader, &image, std::slice::from_ref(&old), 1, &[], false);
    assert!(out.carried.is_empty() && out.restored.is_empty());
    assert_eq!(out.issues.len(), 1);
    assert!(matches!(out.issues[0].source, Source::Missing));
}

/// Clause: the half-open overlap `a < *hi && *lo < b` in `Group::touched`.
/// Edits that end exactly at the opener or start exactly after the
/// definition touch neither input: the vanished group is not charged.
#[test]
fn zz_edits_abutting_a_vanished_group_inputs_do_not_charge_it() {
    let reader = Digest([2; 32]);
    let old = group((20, 32), (0, 12), 3);
    let image = overlay(vec![span((12, 14), (12, 14)), span((18, 20), (18, 20))], 80);
    let mut out = Comparison::default();
    out.observe(reader, &image, std::slice::from_ref(&old), 1, &[], false);
    assert!(out.carried.is_empty() && out.restored.is_empty() && out.issues.is_empty());
}
