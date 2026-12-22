//! Review probes, WP-545 fifth round: other ways an edited overlay file is
//! seen by no comparison, or a gap's main is reached under another name.
use super::*;

/// Replace the `/*gap*/` of `file`, wherever it is.
fn edit(pair: &mut Pair<'_>, file: &str, replacement: &str) {
    let bytes = pair.tree.read(file);
    let lo = bytes.find("/*gap*/").unwrap() as u64;
    pair.set.files.push(FileRef {
        path: path(pair.tree, file).into_bytes(),
        size: bytes.len() as u64,
        content: content_digest(bytes.as_bytes()),
    });
    let mut edit = pair.set.edits[0].clone();
    edit.file = pair.set.files.len() as u64 as _;
    edit.file -= 1;
    edit.lo = lo;
    edit.hi = lo + 7;
    edit.pieces = vec![Piece::Literal(replacement.as_bytes().to_vec())];
    pair.set.edits.push(edit);
}

/// a.cpp only asks whether only.h exists. Its post input table lists the
/// file (consulted), but nothing compared its text.
#[test]
fn zz_r5_has_include_without_entering_is_not_a_compared_read() {
    let t = Tree::new("zz-r5-consulted");
    inputs(&t, "#if __has_include(\"only.h\")\n#endif", GAP);
    let mut pair = Pair::prepare(&t, &[BAD]);
    edit(&mut pair, HEADER, "int changed_only_for_the_gap = 1;");
    pair.check(Some("uncovered_edit"), &[HEADER]);
}

/// The edit is not even C++: a compared reader that had entered it would
/// have failed.
#[test]
fn zz_r5_has_include_of_a_header_broken_by_the_edit() {
    let t = Tree::new("zz-r5-consulted-broken");
    inputs(&t, "#if __has_include(\"only.h\")\n#endif", GAP);
    let mut pair = Pair::prepare(&t, &[BAD]);
    edit(&mut pair, HEADER, "this is not C++ ][;");
    pair.check(Some("uncovered_edit"), &[HEADER]);
}

/// Control: no mention of only.h in a.cpp.
#[test]
fn zz_r5_control_without_has_include() {
    let t = Tree::new("zz-r5-consulted-control");
    inputs(&t, "", GAP);
    let mut pair = Pair::prepare(&t, &[BAD]);
    edit(&mut pair, HEADER, "int changed_only_for_the_gap = 1;");
    pair.check(Some("uncovered_edit"), &[HEADER]);
}

/// Entered, but the edit is in a branch only the gap's configuration takes.
#[test]
fn zz_r5_edit_in_a_branch_the_compared_reader_skips() {
    let t = Tree::new("zz-r5-skipped");
    inputs(&t, INCLUDE, &format!("#define ONLY_GAP\n{GAP}"));
    t.write(HEADER, "#ifdef ONLY_GAP\n/*gap*/\n#endif\n");
    let mut pair = Pair::prepare(&t, &[BAD]);
    edit(&mut pair, HEADER, "int changed_only_for_the_gap = 1;");
    pair.check(Some("uncovered_edit"), &[HEADER]);
}

/// The gap's main is a symlink to an edited file a compared reader covers.
#[test]
fn zz_r5_symlink_main_of_a_covered_edit() {
    let t = Tree::new("zz-r5-main-symlink");
    inputs(&t, "#define OK\n#include \"only.h\"", "");
    t.write(HEADER, "/*gap*/\n#ifndef OK\nmissing_type broken;\n#endif\n");
    fs::remove_file(t.path(BAD)).unwrap();
    std::os::unix::fs::symlink("only.h", t.path(BAD)).unwrap();
    let mut pair = Pair::prepare(&t, &[HEADER]);
    edit(&mut pair, HEADER, "/*ok!*/");
    pair.check(Some("main_edited"), &[HEADER]);
}
