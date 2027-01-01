//! WP-1121 (`spec/exec.md` §6 "Estimate"): the first judgment learns from its own readers
//! what a worker needs, and says so in the run's log.
use super::run_progress::{results, run};
use super::*;

const H: &str = "#pragma once\nnamespace legacy {\ninline int one() { return 1; }\n}\n";
const MAIN: &str = "#include \"h.h\"\nint main() { return legacy::one() - 1; }\n";

/// 40 readers under a budget that has room for one worker at a time by rule 2: the line
/// of the log is there, and the result is that of a run without a budget.
#[test]
fn wp1121_a_judgment_that_learns_changes_no_result() {
    let root = test_root("wp1121-learns");
    let units: Vec<(String, String)> = (1..40)
        .map(|i| {
            let text = format!("#include \"h.h\"\nint f{i}() {{ return legacy::one() + {i}; }}\n");
            (format!("u{i}.cpp"), text)
        })
        .collect();
    let mut files: Vec<(&str, &str)> =
        units.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
    files.push(("h.h", H));
    let of = |memory: &str| {
        let ran = run(&root, MAIN, "", &files, &["--memory", memory]);
        assert_eq!(ran.code, 0, "{}", ran.err);
        let results = results(&root);
        for dir in ["store", "rounds"] {
            fs::remove_dir_all(root.join(dir)).unwrap();
        }
        (ran, results)
    };
    let ((tight, result), (_, free)) = (of("300M"), of("0"));
    assert_eq!(result, free);
    let learned: Vec<_> =
        tight.log.lines().filter(|line| line.contains("] verify estimate: ")).collect();
    let after = "slip: [judgment 1] verify estimate: ";
    let first = learned.first().and_then(|line| line[9..].strip_prefix(after));
    let first = first.unwrap_or_else(|| panic!("{}", tight.log));
    assert!(first.ends_with(" times the map's peak after 32 jobs (was 2.60)"), "{first}");
    let waited = "slip: [judgment 1] waited ";
    assert!(tight.log.contains(waited), "the budget does not bind: {}", tight.log);
}
