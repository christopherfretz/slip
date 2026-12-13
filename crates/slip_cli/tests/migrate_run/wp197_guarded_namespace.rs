//! Checked refusal of nested directive guards that can change an existing qualifier.
use super::wp361_dir_residue::{round_sites, wp361_run_soft};

const RETAINED: &str = "#pragma once\n\
                        namespace legacy::yaml { struct Node { void method(); }; void retained(); }\n";

const IMPORTS: &str = "#include \"dep/yaml.h\"\nnamespace legacy { struct Moved {}; }\n\
                       using namespace legacy;\nusing namespace yaml;\n";

const RETAINED_HEAD: &str = "Moved *moved;\nNode *old;\nvoid yaml::retained() {}\n";

const LATE_OPENING: &str = "namespace legacy::yaml { int late_mover() { return 7; } }\n";

fn check_guarded_pair(tag: &str, files: &[(&str, &str)], tus: &[&str]) {
    let (patch, _, summary, clang) = wp361_run_soft(tag, files, tus, &[]);
    assert!(clang.is_empty(), "{tag}: {clang:?}\n{patch}");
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
