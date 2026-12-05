//! WP-283 review probe: the corpus judges' identity (`corpus::judge`)
//! against a Kiln selection whose LLVM major and libc++ are not the
//! judge clang's. The gate refuses this host (preflight's major and
//! search-list checks); the judges check only `realpath` and
//! `InstalledDir:`.

#![cfg(unix)]

#[path = "common/ci_support.rs"]
mod ci_support;
mod common;

use ci_support::{host_kiln_clangxx, host_slip_exe, make_fake_llvm_prefix};
use common::Fixture;
use std::ffi::OsString;

/// Kiln selects a fake LLVM 22 prefix (its `llvm-config` first on the
/// judge's `PATH`) whose `bin/clang++` is a link to the real clang 19 and
/// whose `include/c++/v1` is its own. The judge's `clang++-19` is the same
/// real file and reports the same `InstalledDir:`, so the judge identifies
/// it, yet Kiln parses against LLVM 22's libc++ while the judge's clang
/// reads LLVM 19's. Expected after a fix: refused (Kiln's `llvm_major`
/// against the oracle's, as each gate step does, N-1).
#[test]
fn zz_review283_judge_accepts_kiln_selecting_another_llvm() {
    let f = Fixture::empty("zz-review283-judge-major");
    let prefix = make_fake_llvm_prefix(&f, "llvm-22", 22, "22.1.0");
    let real = std::fs::canonicalize(host_kiln_clangxx()).unwrap();
    std::fs::remove_file(prefix.join("bin/clang++")).unwrap();
    std::os::unix::fs::symlink(&real, prefix.join("bin/clang++")).unwrap();
    let sys = std::env::var_os("PATH").unwrap_or_default();
    let path: OsString = std::env::join_paths(
        std::iter::once(prefix.join("bin")).chain(std::env::split_paths(&sys)),
    )
    .unwrap();
    let tc = xtask::ci::query_kiln_toolchain(host_slip_exe(), Some(&path)).unwrap();
    // The premise: Kiln selected the prefix, LLVM 22, and its own libc++.
    assert_eq!(tc.llvm_major, Some(22), "{tc:?}");
    assert_eq!(tc.clangxx.as_deref(), Some(prefix.join("bin/clang++").as_path()), "{tc:?}");
    let driver = xtask::corpus::find_tool("clang++-19", Some(&path)).unwrap();
    let r = xtask::corpus::judge::identify(
        host_slip_exe(),
        &[driver.as_path()],
        Some(&path),
        &f.path("work"),
        "corpus migrate",
    );
    let unit: Result<(), String> = Ok(());
    assert!(
        r.is_err(),
        "the judge identified {} (clang 19) as the oracle while Kiln selected LLVM {:?} at {:?} \
         (libc++ {:?}): identify {:?}, unit {:?}",
        driver.display(),
        tc.llvm_major,
        tc.llvm_dir,
        tc.libcxx_include_dirs,
        r.as_ref().map(|_| "ok").map_err(|e| e.clone()),
        unit
    );
}
