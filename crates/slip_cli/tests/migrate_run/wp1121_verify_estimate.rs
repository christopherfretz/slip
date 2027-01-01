//! WP-1121 (`spec/exec.md` §6 "Estimate"): the first judgment learns from its own readers
//! what a worker needs, and says so in the run's log.
use super::run_progress::{results, run};
use super::*;

const H: &str = "#pragma once\nnamespace legacy {\ninline int one() { return 1; }\n}\n";
const MAIN: &str = "#include \"h.h\"\nint main() { return legacy::one() - 1; }\n";

/// The middle one of the peaks that the workers of the run's newest map had.
fn map_peak(root: &Path) -> u64 {
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let plan = Digest::from_hex(get_str(&summary, "plan").unwrap()).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let map = store.latest_run(&plan, Phase::Map).unwrap().unwrap();
    let jobs = RunRecord::from_bytes(&map).unwrap().jobs;
    let mut peaks: Vec<u64> = jobs.iter().map(|job| job.peak_rss).filter(|&p| p != 0).collect();
    peaks.sort_unstable();
    peaks[peaks.len() / 2]
}

/// 40 readers under a budget of four times what a worker of the map needed, as a run
/// without a budget recorded it on this host. Rule 2 estimates a reader at 3.25 times its
/// map's peak, so one has room and a second one waits. The line of the log is there, and
/// the result is that of the run without a budget.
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
        let (results, peak) = (results(&root), map_peak(&root));
        for dir in ["store", "rounds"] {
            fs::remove_dir_all(root.join(dir)).unwrap();
        }
        (ran, results, peak)
    };
    let (_, free, peak) = of("0");
    let (tight, result, _) = of(&(4 * peak).to_string());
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
