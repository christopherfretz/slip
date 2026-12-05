//! Review 289 probe (N-4): a failing libtest case keeps its Scratch and
//! prints it; a passing one removes it. Each case records its path under
//! `$SLIP_TEST_ROOT/zz289-paths/<case>` so the reviewer can look after the run.
mod common;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;

use std::path::{Path, PathBuf};

fn record(case: &str, p: &Path) {
    let d = PathBuf::from(std::env::var_os("SLIP_TEST_ROOT").unwrap()).join("zz289-paths");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join(case), p.to_str().unwrap()).unwrap();
}

#[test]
fn zz289_failing_case_keeps_scratch() {
    let s = scratch::Scratch::new(&common::work_root(), "zz289-fail").unwrap();
    std::fs::write(s.join("evidence.txt"), "evidence").unwrap();
    record("fail", &s);
    assert_eq!(1 + 1, 3, "deliberate failure");
}

#[test]
fn zz289_failing_after_helper_returns_loses_scratch() {
    let helper = || {
        let s = scratch::Scratch::new(&common::work_root(), "zz289-helper").unwrap();
        std::fs::write(s.join("evidence.txt"), "evidence").unwrap();
        record("helper", &s);
        42
    };
    assert_eq!(helper(), 43, "deliberate failure after the helper dropped its scratch");
}

#[test]
fn zz289_passing_case_removes_scratch() {
    let s = scratch::Scratch::new(&common::work_root(), "zz289-pass").unwrap();
    std::fs::write(s.join("evidence.txt"), "evidence").unwrap();
    record("pass", &s);
}

#[test]
#[should_panic(expected = "expected")]
fn zz289_should_panic_case_leaks_scratch() {
    let s = scratch::Scratch::new(&common::work_root(), "zz289-should-panic").unwrap();
    record("should_panic", &s);
    panic!("expected");
}
