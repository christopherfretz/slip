//! Known WP-477 defect. A skipped include depends on an owned macro.
//! After rollback the reader and both headers are unchanged, so the
//! group should be carried. These tests record the current discrepancy
//! until the ownership fix restores that behavior.
use super::*;

pub(super) const SKIPPED: &str = "#ifndef OWN_FLAG\n#include \"missing.h\"\n#endif\n";

fn pending() -> String {
    format!("{CLEAR}#define OWN_FLAG 1\n#include \"dep/observe.h\"\n")
}

fn unchanged_group(root: &Path, summary: &Value) {
    let checked = rounds_of(summary).last().unwrap().get("publication").unwrap();
    assert_eq!(checked.get("checked"), Some(&Value::Bool(true)));
    assert_eq!(get_u64(checked, "nomination_only"), Some(0));
    assert_eq!(get_u64(checked, "unverified"), Some(1));
    let [row] = summary.get("refutations").unwrap().as_array().unwrap() else { panic!() };
    assert_eq!(get_str(row, "cause"), Some("ownership_pending"));
    assert_eq!(row.get("pin"), Some(&Value::Null));
    let place = row.get("place").unwrap();
    assert!(get_str(place, "file").unwrap().ends_with("/dep/observe.h"));
    assert_eq!(get_u64(place, "line"), Some(1));
    assert_eq!(get_u64(place, "column"), Some(1));
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    let a = frozen.iter().find(|r| get_str(r, "main_path").unwrap().ends_with("/a.cpp")).unwrap();
    assert_eq!(get_str(a, "cause"), Some("nomination_only"));
    assert_eq!(get_str(row, "observer"), get_str(a, "observer"));
    assert_eq!(get_u64(summary, "carried_pending_count"), Some(0));
    assert_eq!(get_str(summary, "stop_reason"), Some("unattributed_ownership"));
    assert_eq!(get_str(summary, "plan_state"), Some("incomplete"));
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

#[test]
fn wp492_known_defect_withdrawn_reader_unchanged_group_is_refuted() {
    for judge in ["0", "4"] {
        let root = test_root(&format!("wp492-pending-{judge}"));
        let summary = strict_run(
            &root,
            &pending(),
            judge,
            wp438_judge::SOURCE,
            "using namespace yaml;\n",
            Q,
            &["--max-rounds", "20"],
        );
        check_withdrawal(&summary, judge);
        unchanged_group(&root, &summary);
    }
}

#[test]
fn wp492_known_defect_shared_writer_retry_still_refutes_unchanged_group() {
    let root = test_root("wp492-pending-shared");
    let summary = strict_run(
        &root,
        &pending(),
        "0",
        "namespace legacy { int spare(); }\n",
        "#ifndef OMIT\nusing namespace yaml;\nnamespace legacy { int shared(); }\n#endif\n",
        &format!("{Q}#define OMIT\n#include \"uses.h\"\n"),
        &["--max-rounds", "4", "--max-pins", "2"],
    );
    check_shared_retry(&summary);
    check_shared_pin(&summary);

    // WP-496 counts only published pins. The fifth round adopted the
    // shared pin, and the sixth kept precisely that writer at home.
    let retry = fs::read_to_string(root.join("store/pins-explain.5")).unwrap();
    let [line] = &retry.lines().collect::<Vec<_>>()[..] else { panic!("{retry}") };
    let fields = line.split('\t').collect::<Vec<_>>();
    assert_eq!(fields[0], "adopted");
    let key = fields[1];
    assert_eq!(&fields[2..4], &["shared_with_held_reader", "source=rollback"]);
    assert_eq!(fields[4], format!("subject={key}"));
    let stay = fs::read_to_string(root.join("store/stay-explain.6")).unwrap();
    let writer = format!("S6\tpin\tlegacy::shared()\t{key}\t");
    assert!(stay.lines().any(|line| line.starts_with(&writer)), "{stay}");

    let census = summary.get("stayer_census").unwrap();
    assert_eq!(get_u64(census, "movers"), Some(0));
    assert_eq!(get_u64(census, "stayers"), Some(5));
    assert_eq!(get_u64(census.get("by_rule").unwrap(), "stop:unattributed_ownership"), Some(5));
    assert!(census.get("pinned_by_class").unwrap().as_object().unwrap().is_empty());
    unchanged_group(&root, &summary);
}

#[test]
fn wp492_known_defect_ordinary_gate_lists_no_carried_row() {
    let (patch, summary) = run(
        "wp492-pending-ordinary",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            ("a.cpp", &pending()),
            ("dep/observe.h", SKIPPED),
            ("b.cpp", B),
        ],
        &["a.cpp", "b.cpp"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(summary.get("refutations").unwrap().as_array().unwrap().is_empty());
    assert_eq!(get_u64(&summary, "carried_pending_count"), Some(0));
    nomination_only(&summary);
    assert!(patch.contains(MOVED), "{patch}");
}
