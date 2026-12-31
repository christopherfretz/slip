//! WP-553. A skipped group that reads a macro of the readers is listed, and a
//! changed definition of that macro is refused in the reader that has it.
use super::*;

const CAUSE: &str = "unsupported ownership/skipped-group-reads-owned-macro";

fn rows<'a>(v: &'a Value, name: &str) -> &'a [Value] {
    v.get(name).unwrap().as_array().unwrap()
}

fn listed(summary: &Value, readers: &[&str]) {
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

/// The one pass lists each opener of the reader, on an image that it accepts.
#[test]
fn wp553_an_accepted_image_lists_each_opener() {
    for openers in [1, 2] {
        let root = test_root(&format!("wp553-openers-{openers}"));
        let summary = wp438_judge::once(
            &root,
            "namespace legacy { int spare(); }\n",
            "",
            &[
                ("a.cpp", "#define OWN_FLAG 1\n#include \"dep/observe.h\"\nint observe();\n"),
                ("dep/observe.h", &SKIPPED.repeat(openers)),
            ],
            &[],
        );
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        assert!(rows(&summary, "refutations").is_empty());
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("+namespace acme { int spare();"), "{patch}");
        if openers == 1 {
            listed(&summary, &["/a.cpp"]);
        } else {
            listed_twice(&summary);
        }
    }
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

/// `c.cpp` binds the opener to the macro that is edited in `hook.h`.
fn changed_reader(
    root: &Path,
    a: &str,
    c: &str,
    more: &[(&str, &str)],
    policy: &str,
) -> Vec<String> {
    let main = "namespace legacy { int target(){return 1;} }\n#include \"hook.h\"\nint use(){return OWN_FLAG;}\nnamespace legacy { int spare(); }\n";
    let files = [
        ("a.cpp", a),
        ("c.cpp", c),
        ("hook.h", "#define OWN_FLAG legacy::target()\n"),
        ("dep/observe.h", SKIPPED),
    ];
    let causes = wp438_judge::refused_once(root, main, policy, &[&files, more].concat());
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let [issue] = rows(&summary, "refutations") else { panic!("{summary:?}") };
    assert_eq!(get_str(issue, "cause"), Some("ownership_pending"));
    assert_eq!(issue.get("observer"), unit(&summary, "/c.cpp").get("observer"));
    causes
}

const OTHER: &str = "#include \"hook.h\"\n#include \"dep/observe.h\"\nint other();\n";

// The same opener reads two different definitions. One reader sees a
// rewrite to its definition in a third file. The other's definition stays.
#[test]
fn wp553_one_header_two_readers_only_the_changed_definition_refutes() {
    let root = test_root("wp553-per-reader");
    let a = "#define OWN_FLAG 1\n#include \"dep/observe.h\"\nint observe();\n";
    assert_eq!(changed_reader(&root, a, OTHER, &[], ""), ["ownership_pending hook.h:1"]);
}

// The same beside the readers of `uses.h`, with a row of its own in
// `c.cpp` and without one.
#[test]
fn wp553_a_changed_definition_is_listed_beside_another_refused_reader() {
    let more = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_YAML),
        ("uses.h", USES),
        ("b.cpp", B),
        ("h.h", "#pragma once\ninline namespace legacy {\ninline int s() { return 0; }\n}\n"),
        ("q.cpp", Q),
    ];
    let own_row = format!("{OTHER}namespace legacy {{int independent();}}\n");
    for (tag, c, causes) in [
        ("bare", OTHER, &["ownership_pending hook.h:1", "sema_ambiguous_reference uses.h:1"][..]),
        (
            "own-row",
            &own_row,
            &["Indeterminate", "ownership_pending hook.h:1", "sema_ambiguous_reference uses.h:1"],
        ),
    ] {
        let root = test_root(&format!("wp553-beside-{tag}"));
        let found = changed_reader(&root, &pending(), c, &more, "stay legacy::s()\n");
        assert_eq!(found, causes, "{tag}");
    }
}
