//! Re-check 1 of WP-283 FR1: `oracle-spawn` lint evasions on the new code.

mod common;

use common::Fixture;

fn flagged(src: &str, path: &str) -> (Vec<usize>, String) {
    let f = Fixture::new("zz-review283r1-evasions");
    f.write(path, src);
    let got: Vec<String> =
        xtask::lint::run(f.root()).unwrap().iter().map(ToString::to_string).collect();
    let lines = got
        .iter()
        .filter(|l| l.starts_with(&format!("{path}:")))
        .filter_map(|l| l.split(':').nth(1).and_then(|n| n.parse().ok()))
        .collect();
    (lines, got.join("\n"))
}

/// Each numbered line starts the oracle (`clang++-19`) without
/// `--no-default-config` and with the test's environment, or for a verdict
/// through a constructor that is a claim (`non_compiler`, `subject`).
#[test]
fn zz_review283r1_lint_evasions() {
    // A grouped import: no `oracle::clangxx` token run in the file.
    let a1 = "\
use common::oracle::{self, clangxx};
fn a() {
    let bin = clangxx();
    std::process::Command::new(&bin).arg(\"-fsyntax-only\");
}
";
    let (got, out) = flagged(a1, "crates/slip_cli/tests/zz_a1.rs");
    // `oracle` renamed.
    let a2 = "\
use common::oracle as o;
fn a() {
    let p = o::clangxx();
    std::process::Command::new(&p).arg(\"-fsyntax-only\");
}
";
    let (got2, out2) = flagged(a2, "crates/slip_cli/tests/zz_a2.rs");
    let out = format!("{out}\n{out2}");
    let got = [got, got2].concat();
    // The claim constructors take a compiler.
    let b = "\
fn b() {
    let clang = oracle::clangxx();
    oracle::non_compiler(&clang).arg(\"-fsyntax-only\");
    oracle::non_compiler(\"clang++-19\").arg(\"-fsyntax-only\");
    oracle::subject(&clang).arg(\"-fsyntax-only\");
}
";
    let (got_b, out_b) = flagged(b, "crates/slip_cli/tests/zz_b.rs");
    assert_eq!((got, got_b), (vec![4, 4], vec![3, 4, 5]), "a:\n{out}\nb:\n{out_b}");
}
