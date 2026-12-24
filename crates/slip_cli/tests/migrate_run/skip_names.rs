//! The skip line of a value test names the test that lost its g++ half, prints
//! once per `(test, compiler)` even across repeated lookups and multiple tests
//! in one binary, checks the version filter on both versioned and plain `g++`,
//! and looks up both GCC 13 and GCC 14 across every lookup site.
use super::{case_scratch::Scratch, oracle, proc};
use std::path::Path;

const TEST: &str = "wp476_a_second_pass_names_what_the_first_moved";
const SECOND_TEST: &str = "wp476_two_banks_after_withdrawal_rechecks";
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

/// The missing-GCC lines of `tests` where the GCC names on PATH are `gcc` only.
fn missing_gcc_lines(tests: &[&str], gcc: &[(&str, &Path)]) -> Vec<String> {
    let s = Scratch::in_test_root_or_temp("gcc-lookup").unwrap();
    let bin = s.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for (as_name, target) in gcc {
        let _ = std::os::unix::fs::symlink(target, bin.join(as_name));
    }
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap()) {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let file = entry.file_name();
            let name = file.to_string_lossy();
            if name != "g++" && name != "g++-13" && name != "g++-14" && !bin.join(&file).exists() {
                let _ = std::os::unix::fs::symlink(entry.path(), bin.join(&file));
            }
        }
    }
    let out = proc::program(std::env::current_exe().unwrap())
        .env("PATH", &bin)
        .args(tests)
        .arg("--exact")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{said}{}", String::from_utf8_lossy(&out.stdout));
    let mut lines: Vec<_> = said
        .lines()
        .filter_map(|l| l.split_once(": skipped: missing compiler g++-"))
        .map(|(test, major)| format!("{} {major}", test.rsplit(' ').next().unwrap()))
        .collect();
    lines.sort();
    lines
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

#[test]
fn a_plain_gxx_of_version_14_is_not_gcc_13() {
    let Some(gcc14) = oracle::find_gcc_major("a_plain_gxx_of_version_14_is_not_gcc_13", 14) else {
        return;
    };
    let first = format!("wp476_passes::{TEST}");
    let got = missing_gcc_lines(&[&first], &[("g++", gcc14.path())]);
    assert_eq!(got, [format!("{first} 13")]);
}

#[test]
fn a_plain_gxx_of_version_13_is_gcc_13() {
    let Some(gcc13) = oracle::find_gcc_major("a_plain_gxx_of_version_13_is_gcc_13", 13) else {
        return;
    };
    let first = format!("wp476_passes::{TEST}");
    let got = missing_gcc_lines(&[&first], &[("g++", gcc13.path())]);
    assert_eq!(got, [format!("{first} 14")]);
}

#[test]
fn a_name_with_another_version_is_not_taken() {
    let Some(gcc14) = oracle::find_gcc_major("a_name_with_another_version_is_not_taken", 14) else {
        return;
    };
    let first = format!("wp476_passes::{TEST}");
    let got = missing_gcc_lines(&[&first], &[("g++-13", gcc14.path()), ("g++-14", gcc14.path())]);
    assert_eq!(got, [format!("{first} 13")]);
}

#[test]
fn two_tests_of_one_binary_each_print_their_line() {
    let first = format!("wp476_passes::{TEST}");
    let second = format!("wp476_passes::{SECOND_TEST}");
    let got = missing_gcc_lines(&[&first, &second], &[]);
    let mut want = vec![
        format!("{first} 13"),
        format!("{first} 14"),
        format!("{second} 13"),
        format!("{second} 14"),
    ];
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn every_separate_lookup_asks_for_both_versions() {
    for test in [
        "wp584_compilers::wp584_limit_two_compilers_that_disagree_on_a_constraint",
        "wp584_compilers::wp584_limit_two_compilers_that_disagree_in_the_moving_namespace",
        "lost_calls::known_wrong_an_object_in_a_named_section_changes_its_place_with_gcc",
    ] {
        assert_eq!(missing_gcc_lines(&[test], &[]), [format!("{test} 13"), format!("{test} 14")]);
    }
}
