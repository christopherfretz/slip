//! The file is part of an opener's, an input's and an edit's identity.
//! Two headers of one shape hold their directives and their rewritten
//! macros at the very same offsets.
use super::*;

const READER: Digest = Digest([1; 32]);

/// The same replacement 8..10 in both headers.
fn both() -> Overlay {
    let mut overlay = image(8, 10, 2);
    overlay.files.push(OverlayFile { path: b"/b.h".to_vec(), ..overlay.files[0].clone() });
    overlay
}

fn at(path: &[u8], lo: u64, hi: u64) -> Span {
    (path.to_vec(), lo, hi)
}

/// One opener reads a macro of each header. Two edits changed it, so no
/// unique edit can be charged.
#[test]
fn wp553_equal_spans_in_two_files_are_two_edits() {
    let sites = [Group {
        directive: at(b"/dep.h", 0, 16),
        definitions: vec![at(b"/a.h", 0, 12), at(b"/b.h", 0, 12)],
        ..group()
    }];
    for post in [&[][..], &sites] {
        let mut out = Comparison::default();
        out.observe(READER, &both(), &sites, 1, post, false);
        assert!(out.carried.is_empty() && out.restored.is_empty());
        let [issue] = out.issues.as_slice() else { panic!("{:?}", out.issues) };
        assert_eq!(issue.source, Source::Missing);
    }
}

/// The group of /a.h was edited and vanished. A group of /b.h still opens
/// at the same offsets and carries. It is not the vanished one.
#[test]
fn wp553_an_opener_at_the_same_offsets_of_another_file_accounts_for_nothing() {
    let sibling =
        Group { directive: at(b"/b.h", 20, 32), definitions: vec![at(b"/b.h", 60, 70)], ..group() };
    let pre = [group(), sibling.clone()];
    let overlay = image(8, 10, 2);
    let mut out = Comparison::default();
    out.observe(READER, &overlay, &pre, 2, std::slice::from_ref(&sibling), true);
    assert_eq!(out.carried, [sibling.issue(READER, &overlay).evidence]);
    assert!(out.restored.is_empty());
    let [issue] = out.issues.as_slice() else { panic!("{:?}", out.issues) };
    assert_eq!(issue.source, Source::Pending { file: 0, lo: 8, hi: 10 });
}

/// The opener of /a.h was rewritten and does not project. A post group
/// charged to the same offsets of /b.h names another edit.
#[test]
fn wp553_a_charge_at_the_same_offsets_of_another_file_accounts_for_nothing() {
    let mut overlay = image(26, 28, 2);
    overlay.files.push(OverlayFile { path: b"/b.h".to_vec(), ..overlay.files[0].clone() });
    let post =
        Group { directive: at(b"/b.h", 20, 32), definitions: vec![at(b"/b.h", 0, 12)], ..group() };
    let mut out = Comparison::default();
    out.observe(READER, &overlay, &[group()], 1, &[post], true);
    assert!(out.carried.is_empty() && out.restored.is_empty());
    assert_eq!(out.issues.len(), 2);
    for file in [0, 1] {
        assert!(out.issues.iter().any(|i| i.source == Source::Pending { file, lo: 26, hi: 28 }));
    }
}
