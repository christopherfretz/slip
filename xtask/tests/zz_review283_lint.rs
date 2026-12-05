//! WP-283 review probes for the `oracle-spawn` lint (spec/harness.md §3.2):
//! shapes that start the clang oracle without `tests/common/oracle.rs` and
//! that the lint does not see (fails until the lint or L9 covers them).

mod common;

use common::Fixture;

fn lint(f: &Fixture) -> Vec<String> {
    xtask::lint::run(f.root()).unwrap().iter().map(ToString::to_string).collect()
}

/// Each line spawns `clang++-19` (the oracle the gate identified) without
/// the constructor: no `--no-default-config`, the test's environment
/// inherited. Expected after a fix: every line flagged.
#[test]
fn zz_review283_lint_evasions() {
    let f = Fixture::new("zz-review283-evasions");
    let src = "\
use std::process::Command as Cmd;
fn a(tmp: &std::path::Path) {
    let bin = oracle::clangxx();
    std::process::Command::new(&bin).arg(\"-fsyntax-only\");
    let p = std::path::PathBuf::from(\"/usr/bin/clang++-19\");
    std::process::Command::new(&p).arg(\"-fsyntax-only\");
    std::process::Command::new(\"env\").arg(\"clang++-19\").arg(\"-fsyntax-only\");
    std::process::Command::new(\"sh\").args([\"-c\", \"clang++-19 -fsyntax-only t.cpp\"]);
    Cmd::new(\"clang++-19\").arg(\"-fsyntax-only\");
    let found = oracle::find(&[\"clang++-19\"]).unwrap();
    std::process::Command::new(found).arg(\"-fsyntax-only\");
}
";
    f.write("crates/slip_cli/tests/zz.rs", src);
    let got = lint(&f);
    let lines: Vec<&str> = got
        .iter()
        .filter(|l| l.starts_with("crates/slip_cli/tests/zz.rs:"))
        .map(String::as_str)
        .collect();
    let flagged: Vec<usize> = lines
        .iter()
        .filter_map(|l| l.split(':').nth(1).and_then(|n| n.parse().ok()))
        .collect();
    assert_eq!(flagged, [4, 6, 7, 8, 9, 11], "oracle-spawn output:\n{}", got.join("\n"));
}
