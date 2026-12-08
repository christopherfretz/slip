//! Indeterminate tests (`spec/digest.md` §10, §14): side A only; the units
//! flagged for a cause other than `Pending` are exactly the
//! `indeterminate` lines, and none of those has the cause `Pending`. A
//! unit indeterminate only for `Pending` is ignored while `Area` exists.
//! `expect.txt` has `indeterminate` lines only (`common::pairs::indeterminate`).

mod common;

#[test]
fn indeterminate() {
    common::run_all("indeterminate", common::pairs::indeterminate);
}

/// WP-341: every line of `tests/every-cause.txt` names a test directory and
/// a side, and has at least two causes. The runners check that the lines
/// hold (`common::check_every_cause`).
#[test]
fn every_cause_lines_name_test_directories() {
    let file = common::every_cause_file();
    assert!(!file.is_empty(), "`tests/{}` has no line", common::EVERY_CAUSE);
    for ((dir, side), lines) in file {
        let path = common::manifest().join("tests").join(dir);
        assert!(path.is_dir(), "`{dir}` is not a test directory");
        assert!(matches!(side.as_str(), "A" | "B"), "`{dir}`: side `{side}`");
        for line in lines {
            let (_, causes) = line.split_once('\t').expect("a name and causes");
            assert!(causes.contains("; "), "`{dir}` {side} `{line}`: one cause only");
        }
    }
}
