//! WP-553. A skipped include survives withdrawal of the nomination reader.
//! Keep the original contest, its independent mover and the shared retry.
use super::*;

const SKIPPED: &str = "#ifndef OWN_FLAG\n#include \"missing.h\"\n#endif\n";
const USES: &str = "using namespace yaml;\n";
const CAUSE: &str = "unsupported ownership/skipped-group-reads-owned-macro";

fn pending() -> String {
    format!("{CLEAR}#define OWN_FLAG 1\n#include \"dep/observe.h\"\n")
}

fn rows<'a>(v: &'a Value, name: &str) -> &'a [Value] {
    v.get(name).unwrap().as_array().unwrap()
}

pub(super) fn listed(summary: &Value, readers: &[&str]) {
    let carried = rows(summary, "carried_pending");
    let count = readers.len() as u64;
    assert_eq!(get_u64(summary, "carried_pending_count"), Some(count));
    assert_eq!(get_u64(summary.get("carried_pending_by_cause").unwrap(), CAUSE), Some(count));
    assert_eq!(carried.len(), readers.len());
    for reader in readers {
        let id = unit(summary, reader).get("observer").unwrap();
        let row = carried.iter().find(|r| r.get("observer") == Some(id)).unwrap();
        assert_eq!(rows(row, "causes"), [Value::Str(CAUSE.into())]);
        let place = row.get("place").unwrap();
        assert!(get_str(place, "file").unwrap().ends_with("/dep/observe.h"));
        assert_eq!(get_u64(place, "line"), Some(1));
        assert_eq!(get_u64(place, "column"), Some(1));
    }
}

#[test]
fn wp553_ordinary_gate_lists_the_group_without_clearing_a_nomination() {
    let (patch, summary) = run(
        "wp553-ordinary",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", USES),
            ("a.cpp", &pending()),
            ("dep/observe.h", SKIPPED),
            ("b.cpp", B),
        ],
        &["a.cpp", "b.cpp"],
    );
    // WP-609. The group makes the order unit indeterminate, which rejects
    // the reader. The move is right; WP-627 is to give it back.
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    assert!(patch.is_empty(), "{patch}");
    assert!(rows(&summary, "refutations").is_empty());
    let gates: Vec<_> = rounds_of(&summary).iter().filter_map(|r| r.get("publication")).collect();
    let [first, last] = gates[..] else { panic!("{gates:?}") };
    let [rejected] = rows(first, "rejected") else { panic!("{first:?}") };
    assert_eq!(rejected.get("observer"), unit(&summary, "/a.cpp").get("observer"));
    assert_eq!(get_u64(first, "nomination_only"), Some(0));
    assert!(rows(last, "rejected").is_empty());
    assert_eq!(get_u64(last, "unverified"), Some(0));
    listed(&summary, &["/a.cpp"]);
}

fn strict(tag: &str, judge: &str, shared: bool, openers: usize) {
    let root = test_root(tag);
    let uses = "#ifndef OMIT\nusing namespace yaml;\nnamespace legacy { int shared(); }\n#endif\n";
    let q = format!("{Q}#define OMIT\n#include \"uses.h\"\n");
    let summary = wp438_judge::run_with_options(
        &root,
        judge,
        if shared { "namespace legacy { int spare(); }\n" } else { wp438_judge::SOURCE },
        "stay legacy::s()\n",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", if shared { uses } else { USES }),
            ("a.cpp", &pending()),
            ("dep/observe.h", &SKIPPED.repeat(openers)),
            ("b.cpp", B),
            ("h.h", "#pragma once\ninline namespace legacy {\ninline int s() { return 0; }\n}\n"),
            ("q.cpp", if shared { &q } else { Q }),
        ],
        if shared { &["--max-rounds", "4", "--max-pins", "2"] } else { &["--max-rounds", "20"] },
    );
    let rounds = rounds_of(&summary);
    let gates: Vec<_> = rounds.iter().filter_map(|r| r.get("publication")).collect();
    if !shared {
        wp492_pending::rejected_once(&summary);
        if judge != "0" {
            wp492_pending::judged_image(&root, &summary);
        }
    } else {
        assert_eq!(gates.len(), 3);
        for (index, gate) in gates[..2].iter().enumerate() {
            assert_eq!(get_u64(gate, "unverified"), Some(1));
            assert_eq!(get_u64(gate, "nomination_only"), Some(1));
            assert_eq!(get_u64(gate, "frozen_added"), Some(u64::from(index == 0)));
        }
        assert_eq!(get_u64(&rounds[4], "pins_added"), Some(1));
        let pins = summary.get("stayer_census").unwrap().get("pinned_by_class").unwrap();
        assert_eq!(get_u64(pins, "shared_with_held_reader"), Some(1));
    }
    let frozen = rows(&summary, "frozen_observers");
    assert_eq!(frozen.len(), 2);
    let reader = unit(&summary, "/a.cpp");
    let cause = if shared { "nomination_only" } else { "verify_rejected" };
    assert!(
        frozen
            .iter()
            .any(|r| r.get("observer") == reader.get("observer")
                && get_str(r, "cause") == Some(cause))
    );
    let last = *gates.last().unwrap();
    assert!(get_u64(last, "verify_round") > get_u64(gates[0], "verify_round"));
    assert_eq!(last.get("checked"), Some(&Value::Bool(true)));
    assert_eq!(get_u64(last, "nomination_only"), Some(0));
    assert_eq!(get_u64(last, "unverified"), Some(0));
    assert!(rows(last, "rejected").is_empty());
    assert!(rows(&summary, "refutations").is_empty());
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_str(&summary, "plan_state"), Some("partial"));
    assert!(get_str(&summary, "overlay").is_some());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let files: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
    assert_eq!(files, ["m.cpp"]);
    assert!(patch.contains(if shared {
        "+namespace acme { int spare();"
    } else {
        "+namespace acme::detail"
    }));
    if openers == 1 {
        listed(&summary, &["/a.cpp"]);
    } else {
        listed_twice(&summary);
    }
}

#[test]
fn wp553_withdrawn_reader_keeps_its_tier_and_lists_the_group() {
    strict("wp553-withdrawn", "0", false, 1);
}

#[test]
fn wp553_withdrawn_reader_keeps_both_applied_openers_and_its_tier() {
    strict("wp553-withdrawn-two", "0", false, 2);
}

#[test]
fn wp553_withdrawn_reader_after_a_judged_choice() {
    strict("wp553-judged", "4", false, 1);
}

#[test]
fn wp553_shared_writer_retry_lists_only_the_final_group() {
    strict("wp553-shared", "0", true, 1);
}

#[test]
fn wp553_ladder_lists_each_opener_and_keeps_a_deferred_reader_unverified() {
    let root = test_root("wp553-ladder");
    let summary = wp438_judge::run_with_options(
        &root,
        "4",
        "namespace legacy { int spare(); }\n",
        "",
        &[
            ("a.cpp", "#define OWN_FLAG 1\n#include \"dep/observe.h\"\nint observe();\n"),
            ("dep/observe.h", &SKIPPED.repeat(2)),
        ],
        &["--site-ladders"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let gate = rounds_of(&summary).last().unwrap().get("publication").unwrap();
    assert_eq!(get_u64(gate, "unverified"), Some(1));
    assert!(rows(&summary, "refutations").is_empty());
    listed_twice(&summary);
}

fn listed_twice(summary: &Value) {
    let carried = rows(summary, "carried_pending");
    assert_eq!(get_u64(summary, "carried_pending_count"), Some(2));
    assert_eq!(get_u64(summary.get("carried_pending_by_cause").unwrap(), CAUSE), Some(2));
    assert_eq!(carried.len(), 2);
    for (row, line) in carried.iter().zip([1, 4]) {
        assert_eq!(row.get("observer"), unit(summary, "/a.cpp").get("observer"));
        assert_eq!(get_u64(row.get("place").unwrap(), "line"), Some(line));
        assert_eq!(rows(row, "causes"), [Value::Str(CAUSE.into())]);
    }
}

// The same opener reads two different definitions. One reader sees a
// rewrite to its definition in a third file. The other's definition stays.
#[test]
fn wp553_one_header_two_readers_only_the_changed_definition_refutes() {
    let root = test_root("wp553-per-reader");
    let summary = wp438_judge::run_with_options(
        &root,
        "0",
        "namespace legacy { int target(){return 1;} }\n#include \"hook.h\"\nint use(){return OWN_FLAG;}\nnamespace legacy { int spare(); }\n",
        "",
        &[
            ("a.cpp", "#define OWN_FLAG 1\n#include \"dep/observe.h\"\nint observe();\n"),
            ("c.cpp", "#include \"hook.h\"\n#include \"dep/observe.h\"\nint other();\n"),
            ("hook.h", "#define OWN_FLAG legacy::target()\n"),
            ("dep/observe.h", SKIPPED),
        ],
        &[],
    );
    let [issue] = rows(&summary, "refutations") else { panic!("{summary:?}") };
    assert_eq!(get_str(issue, "cause"), Some("ownership_pending"));
    assert_eq!(get_u64(issue, "round"), Some(1));
    assert_eq!(issue.get("observer"), unit(&summary, "/c.cpp").get("observer"));
    assert!(get_str(issue, "entity").is_some());
    assert_eq!(issue.get("entity"), issue.get("pin"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let files: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
    assert_eq!(files, ["m.cpp"]);
    assert!(patch.contains("+namespace acme { int spare();"), "{patch}");
    assert!(!patch.contains("+namespace acme { int target"), "{patch}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    listed(&summary, &["/a.cpp", "/c.cpp"]);
}

// On rollback a.cpp is withdrawn due to the nomination. c.cpp reads
// the very same opener but binds it to the macro edited in hook.h.
fn strict_pair(tag: &str, applied: bool) {
    let root = test_root(tag);
    let mut c = "#include \"hook.h\"\n#include \"dep/observe.h\"\nint other();\n".to_owned();
    if applied {
        c.push_str("namespace legacy {int independent();}\n");
    }
    let summary = wp438_judge::run_with_options(
        &root,
        "0",
        "namespace legacy { int target(){return 1;} }\n#include \"hook.h\"\nint use(){return OWN_FLAG;}\nnamespace legacy { int spare(); }\n",
        "stay legacy::s()\n",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", USES),
            ("a.cpp", &pending()),
            ("b.cpp", B),
            ("h.h", "#pragma once\ninline namespace legacy {\ninline int s() { return 0; }\n}\n"),
            ("q.cpp", Q),
            ("c.cpp", &c),
            ("hook.h", "#define OWN_FLAG legacy::target()\n"),
            ("dep/observe.h", SKIPPED),
        ],
        &["--max-rounds", "20"],
    );
    let [issue] = rows(&summary, "refutations") else { panic!() };
    assert_eq!(get_str(issue, "cause"), Some("ownership_pending"));
    assert_eq!(issue.get("observer"), unit(&summary, "/c.cpp").get("observer"));
    assert!(get_str(issue, "entity").is_some());
    assert_eq!(issue.get("entity"), issue.get("pin"));
    let gates: Vec<_> = rounds_of(&summary).iter().filter_map(|r| r.get("publication")).collect();
    // WP-609. The gate rejects a.cpp for its order unit, and c.cpp too if it
    // moves something. Before, it held both, and froze them a round later.
    let readers: &[&str] = if applied { &["/a.cpp", "/c.cpp"] } else { &["/a.cpp"] };
    let rejected = rows(gates[0], "rejected");
    assert_eq!(rejected.len(), readers.len());
    for reader in readers {
        let id = unit(&summary, reader).get("observer");
        assert!(rejected.iter().any(|r| r.get("observer") == id));
        assert!(
            rows(&summary, "frozen_observers")
                .iter()
                .any(|r| r.get("observer") == id && get_str(r, "cause") == Some("verify_rejected"))
        );
    }
    assert_eq!(get_u64(gates[0], "frozen_added"), Some(readers.len() as u64));
    assert_eq!(gates.len(), if applied { 2 } else { 3 });
    for (index, gate) in gates.iter().enumerate() {
        assert_eq!(get_u64(gate, "nomination_only"), Some(0));
        assert_eq!(get_u64(gate, "unverified"), Some(u64::from(!applied)));
        assert!(index == 0 || rows(gate, "rejected").is_empty());
    }
    if !applied {
        let c = unit(&summary, "/c.cpp").get("observer");
        assert!(
            rows(&summary, "frozen_observers")
                .iter()
                .any(|r| r.get("observer") == c && get_str(r, "cause") == Some("unverified"))
        );
    }
    listed(&summary, &["/a.cpp", "/c.cpp"]);
    if applied {
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        let files: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
        assert_eq!(files, ["m.cpp"]);
        assert!(patch.contains("+namespace acme { int spare();"), "{patch}");
        assert!(!patch.contains("+namespace acme { int target"), "{patch}");
    } else {
        assert_eq!(get_str(&summary, "stop_reason"), Some("verify_rejected"));
        assert!(get_str(&summary, "overlay").is_none());
    }
}

#[test]
fn wp553_withdrawal_keeps_two_readers_of_one_opener_distinct() {
    strict_pair("wp553-shared-applied", true);
}

#[test]
fn wp553_restoring_a_nomination_reader_never_upgrades_its_deferred_neighbor() {
    strict_pair("wp553-shared-deferred", false);
}
