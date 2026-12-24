//! Probes for the optional-compiler lookups: every compiler that is found is
//! used, and every one that is absent has one counted line.
use super::{case_scratch::Scratch, oracle, proc};

/// Runs `test` alone with the names in `without` off PATH. Its success and the
/// absent compilers of its skip lines, sorted.
fn run_without(test: &str, without: &[&str]) -> (bool, Vec<String>, String) {
    let s = Scratch::in_test_root_or_temp("zz-lookup").unwrap();
    let bin = s.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap()) {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let file = entry.file_name();
            if !without.iter().any(|name| file == *name) && !bin.join(&file).exists() {
                let _ = std::os::unix::fs::symlink(entry.path(), bin.join(&file));
            }
        }
    }
    let out = proc::program(std::env::current_exe().unwrap())
        .env("PATH", &bin)
        .args([test, "--exact"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    let mut lines: Vec<_> = said
        .lines()
        .filter_map(|l| l.split_once(&format!("{test}: skipped: missing compiler ")))
        .map(|(_, compiler)| compiler.to_owned())
        .collect();
    lines.sort();
    (out.status.success(), lines, said + &String::from_utf8_lossy(&out.stdout))
}

/// Holds that `find_gcc_versions` hands on each version that the pair finds.
#[test]
fn zz_every_gcc_that_is_found_is_used() {
    let (gcc13, gcc14) = oracle::find_gcc_pair("zz_every_gcc_that_is_found_is_used");
    let paths =
        |all: Vec<oracle::Subject>| all.iter().map(|gcc| gcc.path().to_owned()).collect::<Vec<_>>();
    let found = paths([gcc13, gcc14].into_iter().flatten().collect());
    assert_eq!(paths(oracle::find_gcc_versions("zz_every_gcc_that_is_found_is_used")), found);
}

/// Holds that the lookup of Clang 22 has its counted line.
#[test]
fn zz_an_absent_clang_22_has_its_line() {
    let test = "wp630_definition_proposals::\
                wp630_known_wrong_clang_looks_again_behind_a_data_member_of_a_member_class";
    let (passed, lines, said) = run_without(test, &["clang++-22"]);
    assert!(passed, "{said}");
    assert_eq!(lines, ["clang++-22"], "{said}");
}

/// Holds that a value test through `gcc_returns_four` passes without a GCC and
/// has a counted line for each version.
#[test]
fn zz_a_value_test_of_the_pin_passes_and_counts_without_gcc() {
    let test = "wp630_type_first::wp630_a_bare_alias_of_a_class_moves_with_its_class";
    let (passed, lines, said) = run_without(test, &["g++", "g++-13", "g++-14"]);
    assert!(passed, "{said}");
    assert_eq!(lines, ["g++-13", "g++-14"], "{said}");
}
