//! Probe tests: which GCC a lookup takes, and the skip lines of every lookup.
use super::{case_scratch::Scratch, proc};

const FIRST: &str = "wp476_passes::wp476_a_second_pass_names_what_the_first_moved";
const SECOND: &str = "wp476_passes::wp476_two_banks_after_withdrawal_rechecks";

/// The missing-GCC lines of `tests` where the GCC names on PATH are `gcc` only.
fn lines(tests: &[&str], gcc: &[(&str, &str)]) -> Vec<String> {
    let s = Scratch::in_test_root_or_temp("zz-lookup").unwrap();
    let bin = s.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap()) {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let file = entry.file_name();
            let name = file.to_string_lossy();
            for (as_name, _) in gcc.iter().filter(|(_, real)| *real == name) {
                let _ = std::os::unix::fs::symlink(entry.path(), bin.join(as_name));
            }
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
fn zz_a_plain_gxx_of_version_14_is_not_gcc_13() {
    let got = lines(&[FIRST], &[("g++", "g++-14")]);
    assert_eq!(got, [format!("{FIRST} 13")]);
}

#[test]
fn zz_a_plain_gxx_of_version_13_is_gcc_13() {
    let got = lines(&[FIRST], &[("g++", "g++-13")]);
    assert_eq!(got, [format!("{FIRST} 14")]);
}

#[test]
fn zz_a_name_with_another_version_is_not_taken() {
    let got = lines(&[FIRST], &[("g++-13", "g++-14"), ("g++-14", "g++-14")]);
    assert_eq!(got, [format!("{FIRST} 13")]);
}

#[test]
fn zz_two_tests_of_one_binary_each_print_their_line() {
    let got = lines(&[FIRST, SECOND], &[("g++-14", "g++-14")]);
    assert_eq!(got, [format!("{FIRST} 13"), format!("{SECOND} 13")]);
}

#[test]
fn zz_every_separate_lookup_asks_for_both_versions() {
    for test in [
        "wp584_compilers::wp584_limit_two_compilers_that_disagree_on_a_constraint",
        "wp584_compilers::wp584_limit_two_compilers_that_disagree_in_the_moving_namespace",
        "lost_calls::known_wrong_an_object_in_a_named_section_changes_its_place_with_gcc",
    ] {
        assert_eq!(lines(&[test], &[]), [format!("{test} 13"), format!("{test} 14")]);
    }
}
