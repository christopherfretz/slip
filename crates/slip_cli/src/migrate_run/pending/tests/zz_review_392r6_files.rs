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
fn zz_equal_spans_in_two_files_are_two_edits() {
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
fn zz_an_opener_at_the_same_offsets_of_another_file_accounts_for_nothing() {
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
fn zz_a_charge_at_the_same_offsets_of_another_file_accounts_for_nothing() {
    let mut overlay = image(26, 28, 2);
    overlay.files.push(OverlayFile { path: b"/b.h".to_vec(), ..overlay.files[0].clone() });
    let post =
        Group { directive: at(b"/b.h", 20, 32), definitions: vec![at(b"/b.h", 0, 12)], ..group() };
    let mut out = Comparison::default();
    out.observe(READER, &overlay, &[group()], 1, &[post], true);
    assert!(out.carried.is_empty() && out.restored.is_empty());
    let mut found: Vec<_> = out.issues.iter().map(|i| i.source.clone()).collect();
    found.sort_by_key(|s| format!("{s:?}"));
    assert_eq!(found, [0, 1].map(|file| Source::Pending { file, lo: 26, hi: 28 }));
}

/// Section 44 names a cause that no recorded group holds, beside one that
/// a group does hold. And the other way round.
#[test]
fn zz_section_52_must_hold_exactly_the_causes_of_section_44() {
    let scratch = crate::case_scratch::Scratch::in_test_root_or_temp("zz-392r6").unwrap();
    let store = Store::open(scratch.as_ref(), slip_exec::store::Access::Exclusive).unwrap();
    for (held, causes) in
        [(&["skipped"][..], &["other", "skipped"][..]), (&["other", "skipped"], &["skipped"])]
    {
        let row = Group { causes: held.iter().map(ToString::to_string).collect(), ..group() };
        let id = store.publish_blob(&encode(&[row])).unwrap();
        let survey = Survey { sites: id, applied: 1 };
        let out = reports::zz_causes(&store, id, survey, causes);
        assert!(out.is_none(), "52 {held:?}, 44 {causes:?}");
    }
}
