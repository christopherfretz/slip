//! The skip line of a value test names the test that lost its g++ half, prints
//! once per `(test, compiler)` even across repeated lookups, and looks up both
//! GCC 13 and GCC 14.
use super::{case_scratch::Scratch, proc};

const TEST: &str = "wp476_a_second_pass_names_what_the_first_moved";
const MULTI_LOOKUP_TEST: &str = "wp585_positions_the_front_end_does_not_prove_keep_the_argument";

/// The skip lines of `full_test` where `name` is not on PATH (`g++` is neither).
fn lines_without(full_test: &str, name: &str) -> Vec<String> {
    let s = Scratch::in_test_root_or_temp("skip-names").unwrap();
    let bin = s.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap()) {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let file = entry.file_name();
            if file != name && file != "g++" && !bin.join(&file).exists() {
                let _ = std::os::unix::fs::symlink(entry.path(), bin.join(&file));
            }
        }
    }
    let out = proc::program(std::env::current_exe().unwrap())
        .env("PATH", &bin)
        .args([full_test, "--exact"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{said}");
    let ending = format!(": skipped: missing compiler {name}");
    said.lines().filter(|l| l.ends_with(&ending)).map(str::to_owned).collect()
}

#[test]
fn the_skip_line_names_the_test() {
    let lines = lines_without(&format!("wp476_passes::{TEST}"), "g++-13");
    assert!(lines.len() == 1 && lines[0].contains(TEST), "{lines:?}");
}

#[test]
fn each_gcc_version_is_looked_up_once_per_test() {
    let single = format!("wp476_passes::{TEST}");
    for name in ["g++-13", "g++-14"] {
        let lines = lines_without(&single, name);
        assert!(lines.len() == 1 && lines[0].contains(TEST), "{name}: {lines:?}");
    }
    let multi = format!("wp218_split_lookup::{MULTI_LOOKUP_TEST}");
    let lines = lines_without(&multi, "g++-13");
    assert!(lines.len() == 1 && lines[0].contains(MULTI_LOOKUP_TEST), "{lines:?}");
}
