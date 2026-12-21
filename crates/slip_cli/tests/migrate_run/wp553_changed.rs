//! WP-553. The condition checks only definedness, but the definition
//! it reads is rewritten. The published image must not contain that edit.
use super::*;

fn changed(tag: &str, ladder: bool) -> Value {
    let root = test_root(tag);
    let mut reader = "#include \"hook.h\"\n#include \"dep/observe.h\"\nint other();\n".to_string();
    if !ladder {
        reader.push_str("namespace legacy {int independent();}\n");
    }
    let summary = wp438_judge::run_with_options(
        &root,
        if ladder { "4" } else { "0" },
        "namespace legacy { int target(){return 1;} }\n#include \"hook.h\"\nint use(){return OWN_FLAG;}\nnamespace legacy { int spare(); }\n",
        "",
        &[
            ("c.cpp", &reader),
            ("hook.h", "#define OWN_FLAG legacy::target()\n"),
            ("dep/observe.h", "#ifndef OWN_FLAG\n#include \"missing.h\"\n#endif\n"),
        ],
        if ladder { &["--max-rounds", "20", "--site-ladders"] } else { &["--max-rounds", "20"] },
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("+++ hook.h"), "published a changed skipped-group input: {patch}");
    assert!(!patch.contains("+namespace acme { int target"), "{patch}");
    summary
}

#[test]
fn wp553_ladder_must_refute_a_changed_skipped_group_definition() {
    let summary = changed("wp553-changed-ladder", true);
    let sites = rounds_of(&summary)[0]
        .get("site_ladders")
        .unwrap()
        .get("sites")
        .unwrap()
        .as_array()
        .unwrap();
    let site = sites.iter().find(|s| get_str(s, "path").unwrap().ends_with("/hook.h")).unwrap();
    assert_eq!(get_u64(site, "rung"), Some(0));
    assert!(!site.get("refutations").unwrap().as_array().unwrap().is_empty());
}

#[test]
fn wp553_a_rule_match_must_not_hide_a_changed_skipped_group_definition() {
    let summary = changed("wp553-changed-applied", false);
    let [issue] = summary.get("refutations").unwrap().as_array().unwrap() else { panic!() };
    assert_eq!(get_str(issue, "cause"), Some("ownership_pending"));
    assert_eq!(issue.get("observer"), unit(&summary, "/c.cpp").get("observer"));
    assert!(get_str(issue, "entity").is_some());
    assert_eq!(issue.get("entity"), issue.get("pin"));
}
