//! `slip units --diff` on a reader whose skipped include names no file that
//! is found, while an owned file ends with the name.
use super::*;

// The stored walk has a row for the name, by the owned files on disk, so the
// replay must ask for them too: else its digest differs and the command fails.
#[test]
fn zz_units_diff_replays_a_reader_of_a_name_that_is_not_found() {
    let program = library(NAMES_BY_NAME);
    let (run, said) = Staged::check("zz-units-missing", &program, None, &[]);
    let row = said.lines().find(|l| l.contains(" is not found and may name owned "));
    assert!(row.is_some_and(|l| l.ends_with(": refused")), "{said}");
    let units = ["units", "--plan", &run.plan, "--only", "m.cpp", "--fields"];
    let listed = run.slip(&units).1;
    let order = listed.lines().find(|l| l.contains("\torder\t")).unwrap();
    let key = order.split("\t").nth(1).unwrap();
    let diff = run.slip(&[&units[..], &["--diff", key, "--round", "1"]].concat());
    assert_eq!(diff.0, 0, "{diff:?}");
    assert!(diff.1.lines().any(|l| l == "equal"), "{}", diff.1);
}
