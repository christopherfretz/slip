//! Review probe (WP-474 round 2). After a rollback withdraws one reader,
//! the strict hold refuses an image that still carries an unverified
//! (nomination-only) reader. The gate names that reader but has nothing to
//! repair, so the run stops `verify_rejected` with nothing published.
//! The brief: a refusal never ends the run by itself; a named reader is
//! stepped back. Expected: an image is published (the unverified reader
//! withheld, or the checked base).
use super::*;

const DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace yaml { int stays_yaml(); }\n\
    namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";
const OWN_YAML: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\n\
    namespace yaml {\n\nint stays_yaml();\n\n}\n}\n";
const A: &str = "#include \"own.h\"\nusing namespace legacy;\n#include \"uses.h\"\n\
    namespace legacy { int owned_fn() { return 1; } }\n\
    int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n";
const B: &str =
    "namespace yaml { int b_yaml(); }\n#include \"uses.h\"\nint user2() { return b_yaml(); }\n";

fn probe(tag: &str, judge: &str) {
    let root = test_root(tag);
    let summary = wp438_judge::run_with_options(
        &root,
        judge,
        wp438_judge::SOURCE,
        "stay legacy::s()\n",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            ("a.cpp", A),
            ("b.cpp", B),
            ("h.h", "#pragma once\ninline namespace legacy {\ninline int s() { return 0; }\n}\n"),
            (
                "q.cpp",
                "#include \"h.h\"\n#define CALL_S s()\nnamespace legacy {\n\
                       inline int m() { return 1; }\n}\ninline int u() { return m() + CALL_S; }\n",
            ),
        ],
        &["--max-rounds", "20"],
    );
    let rounds = rounds_of(&summary);
    let table: Vec<String> = rounds
        .iter()
        .map(|r| {
            let gate = get_field(r, "publication");
            format!(
                "stop={:?} pins_added={:?} frozen_added={:?} gate_unverified={:?} gate_nomination_only={:?}",
                get_str(r, "stop_reason"),
                get_u64(r, "pins_added"),
                get_u64(r, "frozen_added"),
                gate.and_then(|g| get_u64(g, "unverified")),
                gate.and_then(|g| get_u64(g, "nomination_only")),
            )
        })
        .collect();
    eprintln!("{tag}: {}", table.join("\n  "));
    eprintln!(
        "{tag}: summary stop={:?} plan={:?} overlay={:?}",
        get_str(&summary, "stop_reason"),
        get_str(&summary, "plan_state"),
        get_field(&summary, "overlay")
    );
    assert_ne!(get_str(&summary, "stop_reason"), Some("verify_rejected"), "{table:#?}");
    assert!(get_str(&summary, "overlay").is_some(), "nothing published: {table:#?}");
}

/// With the judge (the PR's own F4 fixture).
#[test]
fn zz_review312r2_unverified_reader_after_rollback_still_publishes() {
    probe("zz-review312r2-judge", "4");
}

/// Without the judge: the same stop comes from the ordinary gate.
#[test]
fn zz_review312r2_unverified_reader_after_rollback_still_publishes_no_judge() {
    probe("zz-review312r2-nojudge", "0");
}
