//! WP-553. A reader withdrawn during rollback keeps its original tier
//! and the final gate lists the unchanged group on the actual image. In the
//! closed world there is no such row (WP-710), so every run is an open one.
use super::*;

pub(super) const SKIPPED: &str = "#ifndef OWN_FLAG\n#include \"missing.h\"\n#endif\n";

fn pending() -> String {
    format!("{CLEAR}#define OWN_FLAG 1\n#include \"dep/observe.h\"\n")
}

fn unchanged_group(root: &Path, summary: &Value) {
    let checked = rounds_of(summary).last().unwrap().get("publication").unwrap();
    assert_eq!(checked.get("checked"), Some(&Value::Bool(true)));
    assert_eq!(get_u64(checked, "nomination_only"), Some(0));
    assert_eq!(get_u64(checked, "unverified"), Some(0));
    assert!(summary.get("refutations").unwrap().as_array().unwrap().is_empty());
    wp553_pending::listed(summary, &["/a.cpp"]);
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    let a = frozen.iter().find(|r| get_str(r, "main_path").unwrap().ends_with("/a.cpp")).unwrap();
    assert_eq!(get_str(a, "cause"), Some("nomination_only"));
    assert_eq!(a.get("observer"), unit(summary, "/a.cpp").get("observer"));
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_str(summary, "plan_state"), Some("partial"));
    assert!(get_str(summary, "overlay").is_some());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let files: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
    assert_eq!(files, ["m.cpp"]);
}

#[test]
fn wp492_withdrawn_reader_carries_the_unchanged_group_open_world() {
    for judge in ["0", "4"] {
        let root = test_root(&format!("wp492-pending-{judge}"));
        let summary = strict_run(
            &root,
            &pending(),
            judge,
            wp438_judge::SOURCE,
            (DEP, "using namespace yaml;\n"),
            Q,
            &["--open-world", "--max-rounds", "20"],
        );
        check_withdrawal(&summary, judge);
        unchanged_group(&root, &summary);
    }
}

#[test]
fn wp492_shared_writer_retry_carries_the_unchanged_group_open_world() {
    let root = test_root("wp492-pending-shared");
    let summary = strict_run(
        &root,
        &pending(),
        "0",
        "namespace legacy { int spare(); }\n",
        (DEP, "#ifndef OMIT\nusing namespace yaml;\nnamespace legacy { int shared(); }\n#endif\n"),
        &format!("{Q}#define OMIT\n#include \"uses.h\"\n"),
        &["--open-world", "--max-rounds", "4", "--max-pins", "2"],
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

    let pins = summary.get("stayer_census").unwrap().get("pinned_by_class").unwrap();
    assert_eq!(get_u64(pins, "shared_with_held_reader"), Some(1));
    unchanged_group(&root, &summary);
}

fn ordinary(tag: &str, options: &[&str]) -> (String, Value) {
    run_with(
        tag,
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            ("a.cpp", &pending()),
            ("dep/observe.h", SKIPPED),
            ("b.cpp", B),
        ],
        &["a.cpp", "b.cpp"],
        options,
    )
}

#[test]
fn wp492_ordinary_gate_lists_the_carried_row_open_world() {
    let (patch, summary) = ordinary("wp492-pending-ordinary", &["--open-world"]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(summary.get("refutations").unwrap().as_array().unwrap().is_empty());
    wp553_pending::listed(&summary, &["/a.cpp"]);
    nomination_only(&summary);
    assert!(patch.contains(MOVED), "{patch}");
}

/// In the closed world the same change is published, the group is listed and
/// no row is carried.
#[test]
fn wp710_ordinary_gate_lets_the_group_through() {
    let (patch, summary) = ordinary("wp710-pending-ordinary", &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    group_let_through(&summary, "/dep/observe.h", 1, 1);
    assert!(patch.contains(MOVED), "{patch}");
}
