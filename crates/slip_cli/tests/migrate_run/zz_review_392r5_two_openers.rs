//! Review probe (round 5): the survey counts every applied opener.
use super::*;

const SKIPPED: &str = "#ifndef OWN_FLAG\n#include \"missing.h\"\n#endif\n";

/// As `wp553_withdrawn_reader_keeps_its_tier_and_lists_the_group`, with two
/// openers in the read-only header. Both were applied by the survey walk, so
/// the withdrawn reader keeps its tier and both rows are listed.
#[test]
fn zz_a_withdrawn_reader_with_two_applied_openers_keeps_its_tier() {
    let root = test_root("zz-392r5-two");
    let summary = wp438_judge::run_with_options(
        &root,
        "0",
        wp438_judge::SOURCE,
        "stay legacy::s()\n",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            ("a.cpp", &format!("{A}#define OWN_FLAG 1\n#include \"dep/observe.h\"\n")),
            ("dep/observe.h", &SKIPPED.repeat(2)),
            ("b.cpp", B),
            ("h.h", "#pragma once\ninline namespace legacy {\ninline int s() { return 0; }\n}\n"),
            ("q.cpp", Q),
        ],
        &["--max-rounds", "20"],
    );
    let gate =
        rounds_of(&summary).iter().filter_map(|r| r.get("publication")).last().unwrap().clone();
    assert_eq!(get_u64(&summary, "carried_pending_count"), Some(2));
    assert_eq!(get_u64(&gate, "unverified"), Some(0));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
}
