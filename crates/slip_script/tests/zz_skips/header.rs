//! Probe: every compiler of `COMPILERS` that is not on PATH gives one
//! canonical skip line that the gate's `skips:` summary counts.
use super::{COMPILERS, Scratch, proc};

#[test]
fn zz_each_absent_compiler_is_a_counted_skip() {
    let s = Scratch::new("zz-skips");
    let bin = s.0.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let path = std::env::var_os("PATH").unwrap();
    // Only the oracle and plain g++: every other candidate is absent.
    for name in ["clang++-19", "g++", "ld", "as"] {
        let real = std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.exists()).unwrap();
        std::os::unix::fs::symlink(real, bin.join(name)).unwrap();
    }
    let out = proc::program(std::env::current_exe().unwrap())
        .env("PATH", &bin)
        .args(["s2_1_6_examples_under_another_compiler", "--exact"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    let silent: Vec<_> = COMPILERS
        .iter()
        .filter(|name| !bin.join(name).exists())
        .filter(|name| {
            !said.lines().any(|l| l.ends_with(&format!(": skipped: missing compiler {name}")))
        })
        .collect();
    assert!(silent.is_empty(), "no counted skip line for {silent:?}:\n{said}");
}
