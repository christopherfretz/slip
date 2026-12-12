//! Review probes for WP-423, first round (zz, not for merge). The fixtures the
//! package edited to keep a moving empty reopening, run in their original
//! (corpus) shape. Each test states the behaviour the review expects; a failing
//! test is a finding.
use super::*;
use super::wp361_dir_residue::wp361_run_soft;

const DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace yaml { int stays_yaml(); }\n\
    namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";
/// The original `YAMLParser.h` shape (no separate empty reopening of `yaml`).
const OWN_YAML: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\n\
    namespace yaml {\n\nint stays_yaml();\n\n}\n}\n";

fn pin_none174(summary: &Value) -> u64 {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { return 0 };
    rounds
        .iter()
        .filter_map(|r| match get_field(r, "pin_none_by_reason") {
            Some(Value::Object(m)) => Some(
                m.iter()
                    .filter_map(|(_, v)| if let Value::Int(n) = v { u64::try_from(*n).ok() } else { None })
                    .sum::<u64>(),
            ),
            _ => None,
        })
        .sum()
}

/// Runs, prints one outcome line, and asserts the run is no worse than a
/// verified or dropped-nomination result: Clang accepts, the plan completes
/// refusal-free, and no round has a `pin none` site.
fn soft174(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> String {
    let (patch, report, summary, clang) = wp361_run_soft(tag, files, tus, &[]);
    let verdict = get_str(&report, "verdict").unwrap_or("none").to_owned();
    let groups: Vec<String> = match get_field(&report, "findings").and_then(|f| get_field(f, "groups")) {
        Some(Value::Array(g)) => g
            .iter()
            .map(|g| format!("{}:{}", get_str(g, "kind").unwrap_or("?"), get_str(g, "name").unwrap_or("?")))
            .collect(),
        _ => Vec::new(),
    };
    let line = format!(
        "ZZ174 {tag}: rounds={:?} pins_added={:?} stop={:?} plan={:?} pin_none={} clang_fail={} verdict={verdict} groups={groups:?}",
        get_u64(&summary, "rounds_run"),
        get_u64(&summary, "pins_added"),
        get_str(&summary, "stop_reason"),
        get_str(&summary, "plan_state"),
        pin_none174(&summary),
        clang.len(),
    );
    eprintln!("{line}\n--- patch\n{patch}\n--- clang {clang:?}");
    assert!(clang.is_empty(), "{line}\n{clang:?}\n{patch}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{line}\n{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{line}\n{summary:?}");
    assert_eq!(pin_none174(&summary), 0, "{line}\n{summary:?}");
    assert!(
        verdict == "verified"
            || (!groups.is_empty() && groups.iter().all(|g| g.contains("<using_directive legacy"))),
        "{line}\n{patch}"
    );
    line
}

/// `wp361_kept_follower_through_a_pair_is_written_from_the_root` on its
/// original fixture (main: verified).
#[test]
fn zz174_kept_follower_original_fixture() {
    soft174(
        "zz174-kept-follower",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace yaml;\n\
                 namespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
            ),
        ],
        &["a.cpp"],
    );
}

/// `wp361_kept_follower_in_a_header_is_written_for_every_includer` on its
/// original fixture (main: verified).
#[test]
fn zz174_kept_header_original_fixture() {
    soft174(
        "zz174-kept-header",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            (
                "uses.h",
                "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace yaml;\n",
            ),
            (
                "a.cpp",
                "#include \"uses.h\"\nnamespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + stays_yaml(); }\n",
            ),
            ("b.cpp", "#include \"uses.h\"\nint user2() { return dep_anchor() + stays_yaml(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
}

/// `wp361_kept_follower_in_a_header_whose_includers_see_different_images` on
/// its original fixture (main: one round, verified).
#[test]
fn zz174_kept_mixed_original_fixture() {
    soft174(
        "zz174-kept-mixed",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            (
                "uses.h",
                "#pragma once\n#include \"dep/keep.h\"\nusing namespace legacy;\nusing namespace yaml;\n",
            ),
            (
                "a.cpp",
                "#include \"own.h\"\n#include \"uses.h\"\nnamespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + stays_yaml(); }\n",
            ),
            ("b.cpp", "#include \"uses.h\"\nint user2() { return dep_anchor() + stays_yaml(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
}

/// `wp361_shared_root_directive_followers_in_main_and_header_small` on its
/// original fixture (main: one round, verified).
#[test]
fn zz174_shared_root_small_original_fixture() {
    soft174(
        "zz174-shared-root-small",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", "#pragma once\n#include \"own.h\"\nusing namespace legacy;\n"),
            ("fol.h", "#pragma once\nusing namespace yaml;\n"),
            (
                "a.cpp",
                "#include \"uses.h\"\nusing namespace yaml;\n\
                 namespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
            ),
            (
                "b.cpp",
                "#include \"uses.h\"\n#include \"fol.h\"\nint user2() { return owned_fn() + stays_yaml(); }\n",
            ),
        ],
        &["a.cpp", "b.cpp"],
    );
}

/// `wp379_rebuilt_definition_through_a_pair_unpairs_it` on its original
/// (`IntrinsicImpl.inc`) fixture: no separate empty reopening of `Intrinsic`
/// (main: three rounds, no `pin none`, refusal-free, only the unpaired
/// directive's nomination).
#[test]
fn zz174_wp379_original_fixture() {
    let own = "#pragma once\nnamespace legacy {\nint owned_fn();\n\
        namespace Intrinsic {\ntypedef unsigned ID;\n\
        enum IndependentIntrinsics : unsigned { not_intrinsic = 0, abs = 1 };\n\
        ID getForBuiltin(const char *name);\n}\n}\n#include \"gen/IntrinsicsT.h\"\n";
    let target = "#pragma once\nnamespace legacy {\nnamespace Intrinsic {\n\
        enum TIntrinsics : unsigned { t_add = 10 };\n}\n}\n";
    let imp = "#ifdef GET_FOR_BUILTIN\n\
        Intrinsic::ID Intrinsic::getForBuiltin(const char *name) {\n\
        return *name == 't' ? unsigned(Intrinsic::t_add) : unsigned(Intrinsic::abs);\n}\n#endif\n";
    let a = "#include \"own.h\"\nusing namespace legacy;\n\
        namespace legacy { int owned_fn() { return 1; } }\n\
        #define GET_FOR_BUILTIN\n#include \"gen/IntrinsicImpl.inc\"\n#undef GET_FOR_BUILTIN\n\
        int user() { return owned_fn() + int(Intrinsic::getForBuiltin(\"t\")); }\n";
    let (patch, report, summary) = wp343_run_rebuilt(
        "zz174-wp379",
        &[("own.h", own), ("gen/IntrinsicsT.h", target), ("gen/IntrinsicImpl.inc", imp), ("a.cpp", a)],
        &["a.cpp"],
        true,
        Some("gen"),
    );
    let line = format!(
        "ZZ174 zz174-wp379: rounds={:?} pins_added={:?} stop={:?} plan={:?} pin_none={} verdict={:?}",
        get_u64(&summary, "rounds_run"),
        get_u64(&summary, "pins_added"),
        get_str(&summary, "stop_reason"),
        get_str(&summary, "plan_state"),
        pin_none174(&summary),
        get_str(&report, "verdict"),
    );
    eprintln!("{line}\n--- patch\n{patch}\n--- report {report:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{line}\n{summary:?}");
    assert_eq!(pin_none174(&summary), 0, "{line}\n{summary:?}");
    assert!(!patch.contains("--- gen/"), "{line}\n{patch}");
}
