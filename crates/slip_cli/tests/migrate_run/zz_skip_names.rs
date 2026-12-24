//! Probe: the skip line of a value test names the test that lost its g++
//! half, and both versions are looked up.
use super::{case_scratch::Scratch, proc};

const TEST: &str = "wp476_a_second_pass_names_what_the_first_moved";

/// The skip lines of `TEST` where `name` is not on PATH (`g++` is neither).
fn lines_without(name: &str) -> Vec<String> {
    let s = Scratch::in_test_root_or_temp("zz-skip-names").unwrap();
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
        .args([&format!("wp476_passes::{TEST}"), "--exact"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{said}");
    let ending = format!(": skipped: missing compiler {name}");
    said.lines().filter(|l| l.ends_with(&ending)).map(str::to_owned).collect()
}

#[test]
fn zz_the_skip_line_names_the_test() {
    let lines = lines_without("g++-13");
    assert!(lines.len() == 1 && lines[0].contains(TEST), "{lines:?}");
}

#[test]
fn zz_each_version_is_looked_up() {
    for name in ["g++-13", "g++-14"] {
        assert_eq!(lines_without(name).len(), 1, "{name}");
    }
}
