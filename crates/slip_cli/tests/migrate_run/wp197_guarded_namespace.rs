//! Checked refusal of nested directive guards that can change an existing qualifier.
use slip_model::json::Value;

use super::wp361_dir_residue::{pin_none_sites, round_sites, wp361_run_soft};
use super::{get_str, wp343_verified};

const RETAINED: &str = "#pragma once\n\
                        namespace legacy::yaml { struct Node { void method(); }; void retained(); }\n";

const IMPORTS: &str = "#include \"dep/yaml.h\"\nnamespace legacy { struct Moved {}; }\n\
                       using namespace legacy;\nusing namespace yaml;\n";

const RETAINED_HEAD: &str = "Moved *moved;\nNode *old;\nvoid yaml::retained() {}\n";

const LATE_OPENING: &str = "namespace legacy::yaml { int late_mover() { return 7; } }\n";

fn guarded_run(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Value) {
    let (patch, report, summary, clang) = wp361_run_soft(tag, files, tus, &[]);
    assert!(clang.is_empty(), "{tag}: {clang:?}\n{patch}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{tag}: {summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    assert_eq!(pin_none_sites(&summary), 0, "{tag}: {summary:?}");
    wp343_verified(tag, &report, &patch);
    (patch, summary)
}

fn check_guarded_pair(tag: &str, files: &[(&str, &str)], tus: &[&str]) {
    let (patch, summary) = guarded_run(tag, files, tus);
    assert!(round_sites(&summary, 1, "directive_visibility_unknown") > 0, "{summary:?}");
    assert!(!patch.contains("using namespace ::acme::yaml;"), "{patch}");
    assert!(patch.contains("using namespace ::acme;"), "{patch}");
}

#[test]
fn guarded_namespace_refuses_a_nested_stub_with_an_unproved_head() {
    check_guarded_pair(
        "nested-guard",
        &[
            ("dep/yaml.h", RETAINED),
            ("a.cpp", &format!("{IMPORTS}{RETAINED_HEAD}")),
            ("b.cpp", LATE_OPENING),
        ],
        &["a.cpp", "b.cpp"],
    );
}

#[test]
fn guarded_namespace_refuses_a_nested_stub_with_a_local_late_mover() {
    let src = format!(
        "{IMPORTS}Moved *moved;\nNode *old;\nvoid yaml::Node::method() {{}}\n\
         {LATE_OPENING}int reads_later() {{ return late_mover(); }}\n"
    );
    check_guarded_pair(
        "late-nested-guard",
        &[("dep/yaml.h", RETAINED), ("a.cpp", &src)],
        &["a.cpp"],
    );
}

#[test]
fn guarded_namespace_refuses_a_shared_nested_stub_with_a_late_mover() {
    check_guarded_pair(
        "shared-nested-guard",
        &[
            ("dep/yaml.h", RETAINED),
            ("import.h", IMPORTS),
            ("a.cpp", &format!("#include \"import.h\"\n{RETAINED_HEAD}")),
            (
                "b.cpp",
                &format!(
                    "#include \"import.h\"\n{LATE_OPENING}int reads_later() {{ return late_mover(); }}\n"
                ),
            ),
        ],
        &["a.cpp", "b.cpp"],
    );
}

#[test]
fn guarded_namespace_keeps_the_pair_for_a_respelled_type() {
    let (patch, summary) = guarded_run(
        "nested-guard-respelled-type",
        &[
            ("dep/yaml.h", RETAINED),
            (
                "a.cpp",
                &format!(
                    "{IMPORTS}Moved *moved;\nNode *old;\nnamespace legacy {{ yaml::Node *inside; }}\n"
                ),
            ),
            ("b.cpp", LATE_OPENING),
        ],
        &["a.cpp", "b.cpp"],
    );
    assert_eq!(round_sites(&summary, 1, "directive_visibility_unknown"), 0, "{summary:?}");
    assert!(patch.contains("using namespace ::acme::yaml;"), "{patch}");
    assert!(patch.contains("::legacy::yaml::Node *inside;"), "{patch}");
}

#[test]
fn guarded_namespace_keeps_a_shared_pair_for_a_respelled_using_declaration() {
    let (patch, summary) = guarded_run(
        "shared-guard-respelled-using",
        &[
            ("dep/yaml.h", RETAINED),
            ("import.h", IMPORTS),
            ("heads.h", "#pragma once\nusing yaml::Node;\n"),
            ("a.cpp", "#include \"import.h\"\nMoved *moved;\nNode *old;\n"),
            (
                "b.cpp",
                &format!(
                    "#include \"import.h\"\n#include \"heads.h\"\n{LATE_OPENING}\
                     int reads_later() {{ return late_mover(); }}\n"
                ),
            ),
        ],
        &["a.cpp", "b.cpp"],
    );
    assert_eq!(round_sites(&summary, 1, "directive_visibility_unknown"), 0, "{summary:?}");
    assert!(patch.contains("using namespace ::acme::yaml;"), "{patch}");
    assert!(patch.contains("using ::legacy::yaml::Node;"), "{patch}");
}
