//! A function that only a body declares, and that is defined in another file
//! (WP-800). Its declaration moves with the body, so the definition has to move
//! too, or the program no longer links: verify reads one unit at a time and does
//! not see it. The plan gives the two functions one side (`spec/migrate.md`
//! §2.2, kind 3). `derived_rows/block_scope.txt` has the programs that move.
use super::one_pass::by_digest;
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

/// The site ladders and the engine.
const MODES: [&[&str]; 2] = [&["--site-ladders"], &["--judged-control"]];

#[test]
fn a_body_that_declares_a_function_that_stays_does_not_move() {
    // The definition stays by the policy, is in a file that the run may not edit,
    // or is in no file that it reads.
    type Files = [(&'static str, &'static str)];
    let _judge = by_digest();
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

/// A function that no file of the run defines holds the body that declares it only if it
/// is used (S2, `spec/migrate.md` §4.3; §2.2, kind 4): not if nothing names it, and not if
/// only an unevaluated operand does.
#[test]
fn a_body_that_declares_a_function_no_file_defines_stays_only_if_it_uses_it() {
    let _judge = by_digest();
    let bodies =
        [("unused", "1", true), ("sizeof", "sizeof(g()) == 4", true), ("used", "g()", false)];
    for (name, value, moves) in bodies {
        let body = format!("{{ inline int f() {{ int g(); return {value}; }} }}");
        let main = format!("namespace legacy {body}\nint main() {{ return legacy::f(); }}\n");
        for standard in ["c++17", "c++20", "c++23"] {
            for (mode, options) in MODES.iter().enumerate() {
                let tag = format!("block-scope-no-file-{name}-{mode}-{standard}");
                let root = test_root(&tag);
                let files = [("other.cpp", OTHER)];
                run_with_standard(&root, "", &main, "", &files, options, standard);
                let patch = fs::read_to_string(root.join("final.patch")).unwrap();
                assert!(patch.contains("+namespace acme { inline int h()"), "{tag}: {patch}");
                let moved = patch.contains(&format!("+namespace acme {body}"));
                assert_eq!(moved, moves, "{tag}: {patch}");
                let changed = patch.lines().filter(|l| l.starts_with("+++ ")).count();
                assert_eq!(changed, 1 + usize::from(moves), "{tag}: {patch}");
            }
        }
    }
}

/// A declaration in a lambda that no unit writes stops the run while its facts are
/// read, before there is a plan. A judged run publishes nothing either.
#[test]
fn a_body_that_no_unit_holds_stops_before_the_plan() {
    let _judge = by_digest();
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
            // The judged run goes on without the file, and lists it (WP-992).
            let end = if mode == 1 { ("conflicts", Some(1)) } else { ("fold_error", None) };
            assert_eq!(get_str(&summary, "stop_reason"), Some(end.0), "{tag}");
            assert_eq!(get_u64(&summary, "plan_gaps"), end.1, "{tag}");
        }
    }
}
