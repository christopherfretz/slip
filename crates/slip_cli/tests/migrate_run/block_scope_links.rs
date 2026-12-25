//! A function that only a body declares, and that is defined in another file
//! (WP-800). Its declaration moves with the body, so the definition has to move
//! too, or the program no longer links: verify reads one unit at a time and does
//! not see it. The plan gives the two functions one side (`spec/migrate.md`
//! §2.2, kind 3). `derived_rows/block_scope.txt` has the programs that move.
use super::wp438_judge::{run_that_stops, run_with_standard};
use super::*;

const MAIN: &str = "namespace legacy { inline int f() { int g(); return g(); } }
int main() { return legacy::f(); }
";
/// Another reader, which moves in every run.
const OTHER: &str = "namespace legacy { inline int h() { return 1; } }
int k() { return legacy::h(); }
";
const DEFINITION: &str = "namespace legacy { int g() { return 1; } }\n";

/// The ordinary run, the site ladders and the engine.
const MODES: [&[&str]; 3] = [&[], &["--site-ladders"], &["--judged-control"]];

#[test]
fn a_body_that_declares_a_function_that_stays_does_not_move() {
    // The definition stays by the policy, is in a file that the run may not edit,
    // or is in no file that it reads.
    type Files = [(&'static str, &'static str)];
    let cases: [(&str, &str, &Files); 3] = [
        ("policy", "stay legacy::g\n", &[("other.cpp", OTHER), ("g.cpp", DEFINITION)]),
        (
            "read-only",
            "",
            &[("other.cpp", OTHER), ("dep/g.h", DEFINITION), ("g.cpp", "#include \"dep/g.h\"\n")],
        ),
        ("unread", "", &[("other.cpp", OTHER)]),
    ];
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode, options) in MODES.iter().enumerate() {
            for (name, policy, files) in cases {
                let tag = format!("block-scope-{name}-{mode}-{standard}");
                let root = test_root(&tag);
                run_with_standard(&root, "", MAIN, policy, files, options, standard);
                let patch = fs::read_to_string(root.join("final.patch")).unwrap();
                let mut changed = patch.lines().filter_map(|l| l.strip_prefix("+++ "));
                assert!(changed.next().is_some_and(|l| l.ends_with("other.cpp")), "{tag}: {patch}");
                assert_eq!(changed.next(), None, "{tag}: {patch}");
            }
        }
    }
}

/// A declaration in a lambda that no unit writes stops the run while its facts are
/// read, before there is a plan.
#[test]
fn a_body_that_no_unit_holds_stops_before_the_plan() {
    let main = "namespace legacy {
inline int f() { return 1; }
static_assert([] { int g(); return true; }());
}
int main() { return legacy::f(); }
";
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode, options) in MODES.iter().enumerate() {
            let tag = format!("block-scope-unheld-{mode}-{standard}");
            let summary = run_that_stops(&test_root(&tag), main, "", &[], options, standard);
            assert_eq!(get_str(&summary, "stop_reason"), Some("fold_error"), "{tag}");
        }
    }
}
