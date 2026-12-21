//! Review probes for the WP-481 r3 planner-backed harness filter: the two
//! clauses of the new code that no named test pins.

#![cfg(unix)]

#[path = "common/ci_support.rs"]
mod ci_support;
mod common;

use ci_support::{host_slip_exe, json_escape};
use common::Fixture;
use std::collections::BTreeSet;
use xtask::corpus::targets::{
    LeftOutEntry, db_entries_left_out_text, filter_database_paths_with_plan,
    filter_database_with_plan,
};

/// `slip plan` excludes `c++ -x "" -c a.cpp` as `unsupported_language` with an
/// EMPTY detail (Kiln: `-x` value not recognised, the value being ""). The
/// left-out label must be `unsupported_language`, never an empty `()`.
#[test]
fn zz_empty_x_value_is_labelled_unsupported_language() {
    let f = Fixture::empty("zz-wp481-r3-empty-x");
    let src = f.path("src");
    let build = f.path("build");
    let work = f.path("work");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    let a = src.join("a.cpp");
    std::fs::write(&a, "int a = 1;\n").unwrap();
    let a_s = json_escape(&a.display().to_string());
    let db = format!(
        "[\n  {{\"directory\":\"{}\",\"arguments\":[\"c++\",\"-x\",\"\",\"-c\",\"{a_s}\"],\"file\":\"{a_s}\"}}\n]\n",
        json_escape(&build.display().to_string()),
    );
    let units = BTreeSet::from(["a.cpp".to_owned()]);
    let res =
        filter_database_with_plan(host_slip_exe(), db.as_bytes(), &src, &units, &work).unwrap();
    assert_eq!(
        res.left_out,
        vec![LeftOutEntry {
            path: "a.cpp".to_owned(),
            language: "unsupported_language".to_owned()
        }]
    );
    assert_eq!(
        db_entries_left_out_text(&res.left_out).as_deref(),
        Some("db_entries_left_out=1(unsupported_language)")
    );
    let (_, sliced) = filter_database_paths_with_plan(
        host_slip_exe(),
        db.as_bytes(),
        &[src.display().to_string()],
        &work,
    )
    .unwrap();
    assert_eq!(sliced.len(), 1, "{sliced:?}");
    assert_eq!(sliced[0].language, "unsupported_language");
}

/// A database the harness splits into entries but `slip plan` cannot read
/// (exit 3, `not JSON`): the filter's error must say `slip plan` failed, with
/// its exit status and its stderr, not only that no plan line came back.
#[test]
fn zz_plan_failure_reports_exit_status_and_stderr() {
    let f = Fixture::empty("zz-wp481-r3-plan-fails");
    let work = f.path("work");
    let src = f.path("src");
    std::fs::create_dir_all(&src).unwrap();
    let db = br#"[{"directory":"/c/build" "file":"/c/src/a.cpp"}]"#;
    let units = BTreeSet::from(["a.cpp".to_owned()]);
    let err = filter_database_with_plan(host_slip_exe(), db, &src, &units, &work).unwrap_err();
    assert!(err.contains("`slip plan` failed (exit 3)"), "{err}");
    assert!(err.contains("not JSON"), "{err}");
    let err =
        filter_database_paths_with_plan(host_slip_exe(), db, &[String::new()], &work).unwrap_err();
    assert!(err.contains("`slip plan` failed (exit 3)") && err.contains("not JSON"), "{err}");
}
