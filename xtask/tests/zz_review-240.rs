//! Review probes for WP-240 (PR #85). Not for merge.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::Fixture;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use xtask::ci;
use xtask::test_runner::{extract_and_filter_output, parse_skip_reason};

fn stub(f: &Fixture, rel: &str, out: &str) {
    f.write(rel, &format!("#!/bin/sh\necho '{out}'\nexit 0\n"));
    let p = f.path(rel);
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&p);
}

/// A complete fake host except for the clang driver, which `place` adds.
fn host(tag: &str) -> (Fixture, PathBuf, PathBuf) {
    let f = Fixture::new(tag);
    let bin = f.path("bin");
    let root = f.path("root");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    for (n, v) in [
        ("rustc", "rustc 1.95.0"),
        ("patch", "patch"),
        ("df", "df"),
        ("git", "git"),
        ("python3", "Python 3"),
    ] {
        stub(&f, &format!("bin/{n}"), v);
    }
    f.write("root/usr/lib/llvm-19/include/c++/v1/ranges", "//\n");
    f.write("root/usr/include/c++/14/cstddef", "//\n");
    f.write("kiln/.git/HEAD", "7445c40de03c917f23084128f8ce0601d7d8dfc2\n");
    (f, bin, root)
}

/// The lookup the tests that still skip silently use (`relocate_render.rs`,
/// `pitfalls.rs` `compiler()`): `clang++-19`, else `clang++`, on PATH.
fn tests_compiler(path: &Path) -> Option<PathBuf> {
    ["clang++-19", "clang++"].iter().map(|n| path.join(n)).find(|p| p.is_file())
}

/// Q3: only `clang-19` on PATH passes preflight; the tests' `compiler()`
/// finds nothing, so pitfalls tier T2 / relocate_render / relocate_blocks
/// skip silently.
#[test]
fn zz_p1_clang19_only_passes_preflight_but_tests_find_no_compiler() {
    let (f, bin, root) = host("zz240-p1");
    stub(&f, "bin/clang-19", "Debian clang version 19.1.7");
    let mut env = ci::StepEnv::isolated(Some(bin.clone().into_os_string()));
    env.host_root = root;
    let info = ci::probe_host(f.root(), &env);
    assert!(ci::check_preflight(&info, &env).is_empty(), "{info:?}");
    assert_eq!(tests_compiler(&bin), None);
}

/// Q3: clang only in `<root>/usr/lib/llvm-19/bin` (not on PATH) passes
/// preflight; no test looks there.
#[test]
fn zz_p2_llvm_bin_only_passes_preflight() {
    let (f, bin, root) = host("zz240-p2");
    stub(&f, "root/usr/lib/llvm-19/bin/clang-19", "Debian clang version 19.1.7");
    let mut env = ci::StepEnv::isolated(Some(bin.clone().into_os_string()));
    env.host_root = root;
    let info = ci::probe_host(f.root(), &env);
    assert!(ci::check_preflight(&info, &env).is_empty(), "{info:?}");
    assert_eq!(tests_compiler(&bin), None);
}

/// Q1: the pitfalls catalogue's T2 skip is reported only in its summary
/// line (printed uncaptured); the runner does not count it.
#[test]
fn zz_p3_pitfalls_t2_skip_is_not_counted() {
    let line = "pitfalls: 40 rows, 120 trees: PASS 100 XFAIL 20 FAIL 0 XPASS 0 ERROR 0 SKIP(T2) 120";
    assert_eq!(parse_skip_reason(line), None);
    let stdout = format!("\nrunning 1 test\n{line}\ntest catalogue ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.00s\n\n");
    let (_, _, skips, _) = extract_and_filter_output("pitfalls", stdout.as_bytes(), b"", true, true);
    assert!(skips.is_empty());
}

/// Q2: `SKIP <text>: <unit>` aggregates by the unit, not the cause.
#[test]
fn zz_p4_item7_reason_is_the_unit_name() {
    let r = parse_skip_reason("SKIP item 7 unit (clang's dump over the limit): llvm/lib/A.cpp");
    assert_eq!(r.as_deref(), Some("llvm/lib/A.cpp"));
}

/// Q2: a skip line glued to libtest's `test x ... ` prefix (single-threaded
/// run, uncaptured child output) is lost.
#[test]
fn zz_p5_skip_glued_to_test_line_is_lost() {
    assert_eq!(parse_skip_reason("test a::b ... skipped: no clang++-19"), None);
}

/// Q2: a failing binary's output is returned unchanged (successes block kept).
#[test]
fn zz_p6_failing_binary_output_is_unfiltered() {
    let stdout = "\nrunning 2 tests\ntest a ... ok\ntest b ... FAILED\n\nsuccesses:\n\n---- a stdout ----\nskipped: x\nnoise\n\nsuccesses:\n    a\n\nfailures:\n\n---- b stdout ----\npanic\n\nfailures:\n    b\n\ntest result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n";
    let (out, _, skips, surfaced) =
        extract_and_filter_output("bin", stdout.as_bytes(), b"", false, true);
    assert_eq!(out, stdout.as_bytes());
    assert_eq!(skips.len(), 1);
    assert!(surfaced.is_empty());
}

/// Q2: the skip inside a passing binary's successes block is surfaced, and
/// the noise is stripped.
#[test]
fn zz_p7_passing_binary_skip_surfaced_noise_stripped() {
    let stdout = "\nrunning 1 test\ntest a ... ok\n\nsuccesses:\n\n---- a stdout ----\nnoise\na: skipped: why\n\nsuccesses:\n    a\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n";
    let (out, _, skips, surfaced) =
        extract_and_filter_output("bin", stdout.as_bytes(), b"", true, true);
    let out = String::from_utf8(out).unwrap();
    assert!(!out.contains("noise"), "{out}");
    assert_eq!(skips.len(), 1);
    assert_eq!(surfaced, ["a: skipped: why"]);
}
