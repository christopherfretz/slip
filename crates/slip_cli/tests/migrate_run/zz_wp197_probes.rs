//! Review probes for the guarded nested directive refusal.
use super::get_str;
use super::wp361_dir_residue::{round_sites, wp361_run_soft};

const RETAINED: &str =
    "#pragma once\nnamespace legacy::yaml { struct Node {}; void retained(); }\n";

const IMPORTS: &str = "#include \"dep/yaml.h\"\nnamespace legacy { struct Moved {}; }\n\
                       using namespace legacy;\nusing namespace yaml;\nMoved *moved;\nNode *old;\n";

const LATE_OPENING: &str = "namespace legacy::yaml { int late_mover() { return 7; } }\n";

fn report(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> u64 {
    let (patch, verify, summary, clang) = wp361_run_soft(tag, files, tus, &[]);
    let refused = round_sites(&summary, 1, "directive_visibility_unknown");
    let verdict = get_str(&verify, "verdict").map(str::to_owned);
    eprintln!("PROBE {tag}: refused_r1={refused} verify={verdict:?} clang_fail={}", clang.len());
    eprintln!("PROBE {tag}: clang={clang:?}");
    eprintln!("PROBE {tag}: patch=\n{patch}");
    eprintln!("PROBE {tag}: summary={summary:?}");
    assert!(clang.is_empty(), "{tag}: clang rejects the image: {clang:?}\n{patch}");
    refused
}

/// The nested name is read by a namespace alias target, not a qualifier.
#[test]
fn zz_alias_target_reads_nested_name() {
    let _ = report(
        "zz-alias",
        &[
            ("dep/yaml.h", RETAINED),
            ("a.cpp", &format!("{IMPORTS}namespace y = yaml;\ny::Node *via_alias;\n")),
            ("b.cpp", LATE_OPENING),
        ],
        &["a.cpp", "b.cpp"],
    );
}

/// The nested name is read by a later block-scope using-directive.
#[test]
fn zz_block_directive_reads_nested_name() {
    let _ = report(
        "zz-block",
        &[
            ("dep/yaml.h", RETAINED),
            (
                "a.cpp",
                &format!("{IMPORTS}int f() {{ using namespace yaml; Node *n = nullptr; return n != nullptr; }}\n"),
            ),
            ("b.cpp", LATE_OPENING),
        ],
        &["a.cpp", "b.cpp"],
    );
}

/// A head Slip respells itself (main writes `::legacy::yaml::Node`, compiles, verifies)
/// needs no refusal of the nested guard.
#[test]
fn zz_head_inside_old_namespace() {
    let refused = report(
        "zz-inside",
        &[
            ("dep/yaml.h", RETAINED),
            ("a.cpp", &format!("{IMPORTS}namespace legacy {{ yaml::Node *inside; }}\n")),
            ("b.cpp", LATE_OPENING),
        ],
        &["a.cpp", "b.cpp"],
    );
    assert_eq!(refused, 0, "a respelled head refused the guarded pair");
}

/// A mover opens the nested namespace before the directive (plain pair, no guard).
#[test]
fn zz_early_mover_plain_pair() {
    let src = "#include \"dep/yaml.h\"\nnamespace legacy { struct Moved {}; }\n\
               namespace legacy::yaml { int early_mover() { return 1; } }\n\
               using namespace legacy;\nusing namespace yaml;\nMoved *moved;\nNode *old;\n\
               void yaml::retained() {}\nint early = early_mover();\n";
    let _ = report("zz-early", &[("dep/yaml.h", RETAINED), ("a.cpp", src)], &["a.cpp"]);
}

/// A using-declaration head Slip respells itself (main writes `using ::legacy::yaml::Node;`,
/// compiles, verifies) needs no refusal of the nested guard.
#[test]
fn zz_header_head_other_observer() {
    let refused = report(
        "zz-hdr-head",
        &[
            ("dep/yaml.h", RETAINED),
            ("import.h", "#include \"dep/yaml.h\"\nnamespace legacy { struct Moved {}; }\nusing namespace legacy;\nusing namespace yaml;\n"),
            ("heads.h", "#pragma once\nusing yaml::Node;\n"),
            ("a.cpp", "#include \"import.h\"\nMoved *moved;\nNode *old;\n"),
            ("b.cpp", &format!("#include \"import.h\"\n#include \"heads.h\"\n{LATE_OPENING}int reads_later() {{ return late_mover(); }}\n")),
        ],
        &["a.cpp", "b.cpp"],
    );
    assert_eq!(refused, 0, "a respelled head refused the guarded pair");
}

/// The nested name is read by a later namespace-scope using-directive in another namespace.
#[test]
fn zz_inner_namespace_directive_reads_nested_name() {
    let _ = report(
        "zz-inner-dir",
        &[
            ("dep/yaml.h", RETAINED),
            ("a.cpp", &format!("{IMPORTS}namespace other {{ using namespace yaml; Node *n; }}\n")),
            ("b.cpp", LATE_OPENING),
        ],
        &["a.cpp", "b.cpp"],
    );
}

/// The nested name is read by a block-scope namespace alias.
#[test]
fn zz_block_alias_reads_nested_name() {
    let _ = report(
        "zz-block-alias",
        &[
            ("dep/yaml.h", RETAINED),
            ("a.cpp", &format!("{IMPORTS}int g() {{ namespace y = yaml; y::Node *n = nullptr; return n != nullptr; }}\n")),
            ("b.cpp", LATE_OPENING),
        ],
        &["a.cpp", "b.cpp"],
    );
}
