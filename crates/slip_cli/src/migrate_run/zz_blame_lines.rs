//! Review probe (WP-465). A verify finding's mark is Kiln's physical
//! (line, column), counted on the text Kiln decoded from the buffer.
//! `point` turns it back into a byte offset by re-reading the raw file's
//! line ends. Kiln already has the offset (`SourceManager::offset_of`).

use super::{line_starts, point};
use slip_kiln::kiln::source::SourceManager;
use slip_model::verdict::Site as Mark;

#[test]
fn zz_finding_point_matches_kilns_own_offset() {
    let dir = std::env::temp_dir().join(format!("zz-blame-lines-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("pattern.h");
    // One byte that is not UTF-8, in a comment before the reference.
    let raw: &[u8] = b"int a; /*\xff*/ int target = 0;\n";
    std::fs::write(&path, raw).unwrap();

    let sm = SourceManager::new();
    let file = sm.load_file(&path).unwrap();
    // The diagnostic path refuses such a buffer (`load_report().is_clean()`).
    assert!(!sm.load_report(file).is_clean());
    // Kiln's own (line, column) of `target`, as the trace mark records it.
    let kiln_offset = sm.line_text(file, 1).unwrap().find("target").unwrap();
    let lc = sm.line_col(sm.loc(file, u32::try_from(kiln_offset).unwrap())).unwrap();
    assert_eq!((lc.line, lc.col as usize), (1, kiln_offset + 1));

    let raw_offset = raw.windows(6).position(|w| w == b"target").unwrap() as u64;
    let mark = Mark { line: u64::from(lc.line), column: u64::from(lc.col), ..Mark::default() };
    let derived = point(&line_starts(raw), raw.len() as u64, &mark);
    let _ = std::fs::remove_dir_all(&dir);
    // Fails at the PR head: Slip's re-derived point is 2 bytes past `target`.
    assert_eq!(derived, Some(raw_offset), "raw {raw_offset}, kiln col {}", lc.col);
}

/// A primary range that merely contains an edit outranks the caret's own
/// (unedited) site: the edit is stepped back although the error sits in
/// the unedited site's bytes and no frame names the edit.
#[test]
fn zz_range_containing_an_edit_does_not_outrank_the_caret_site() {
    use super::tests::{diag, fixture};
    use super::{Index, Kind, Target};
    let (survey, image, ladders, movers) = fixture();
    let index = Index::new(&survey, &image, &ladders, &movers);
    // POST "+aaa b cc d\r\ne": edit `aaa` at 1..4, unedited `b` at 5..6.
    let mut d = diag(&[(Kind::Caret, 5), (Kind::Range, 1)]);
    d.sites[1].hi = 6;
    let unedited = slip_reduce::ladder::Site::Range(slip_reduce::ladder::Range {
        path: b"/src/pattern.h".to_vec(),
        lo: 2,
        hi: 3,
    });
    // Caret alone: the unedited site.
    assert_eq!(index.diagnostic(&diag(&[(Kind::Caret, 5)])), Target::Unedited(unedited.clone()));
    // Same caret plus an enclosing range: blamed on the edit instead.
    assert_eq!(index.diagnostic(&d), Target::Unedited(unedited));
}
