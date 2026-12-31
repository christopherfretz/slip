//! Projected visibility of the retained leg of a using-directive pair.
use super::*;
use wp361_dir_residue::{round_sites, wp361_run_soft};

#[test]
fn paired_nomination_retargets_when_only_the_moved_root_is_visible() {
    let (patch, report, _) = wp343_run_edited(
        "old-leg-absent",
        &[
            ("dep/nested.h", "namespace legacy::nested { int stays(); }\n"),
            ("dep.cpp", "#include \"dep/nested.h\"\n"),
            ("a.cpp", "namespace legacy { int moves() { return 1; } }\nusing namespace legacy;\n"),
        ],
        &["a.cpp", "dep.cpp"],
        false,
    );
    assert!(patch.contains("\n+using namespace ::acme;\n"), "{patch}");
    assert!(!patch.contains("\n+using namespace legacy;"), "{patch}");
    wp343_verified("old-leg-absent", &report, &patch);
}

#[test]
fn paired_nomination_retargets_a_nested_path_with_no_visible_old_terminal() {
    let (patch, report, _) = wp343_run_edited(
        "old-nested-leg-absent",
        &[
            ("dep/old_root.h", "namespace legacy { int stays_at_root(); }\n"),
            ("dep/nested.h", "namespace legacy::inner::nested { int stays_elsewhere(); }\n"),
            ("dep.cpp", "#include \"dep/nested.h\"\n"),
            (
                "a.cpp",
                "#include \"dep/old_root.h\"\nnamespace legacy::inner { int moves() { return 1; } }\n\
                 using namespace ::legacy::inner;\n",
            ),
        ],
        &["a.cpp", "dep.cpp"],
        false,
    );
    assert!(patch.contains("\n+using namespace ::acme::inner;\n"), "{patch}");
    assert!(!patch.contains("\n+using namespace ::legacy::inner;"), "{patch}");
    wp343_verified("old-nested-leg-absent", &report, &patch);
}

#[test]
fn paired_nomination_keeps_a_visible_old_leg() {
    let (patch, report) = wp343_run(
        "old-leg-present",
        &[
            ("dep/nested.h", "namespace legacy::nested { inline int stays() { return 2; } }\n"),
            (
                "a.cpp",
                "#include \"dep/nested.h\"\nnamespace legacy { int moves() { return 1; } }\n\
                 using namespace legacy;\nint user() { return moves() + nested::stays(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(patch.contains("\n+using namespace legacy; using namespace ::acme;\n"), "{patch}");
    wp343_verified("old-leg-present", &report, &patch);
}

/// On the old loop, which holds the movers that the one pass moves.
fn assert_nominee_pins(tag: &str, files: &[(&str, &str)], tus: &[&str]) {
    let (patch, report, summary, clang) = wp361_run_soft(tag, files, tus, &[ORDINARY]);
    assert!(clang.is_empty(), "{tag}: {clang:?}\n{patch}");
    assert!(round_sites(&summary, 1, "directive_visibility_unknown") > 0, "{tag}: {summary:?}");
    assert!(get_u64(&summary, "pins_added").unwrap_or_default() > 0, "{tag}: {summary:?}");
    assert!(
        !patch.lines().any(|line| line.starts_with("+using namespace ::acme")),
        "{tag}: {patch}"
    );
    if !matches!(report, Value::Null) {
        wp343_verified(tag, &report, &patch);
    }
}

fn assert_nominee_refused(tag: &str, files: &[(&str, &str)], tus: &[&str], causes: &[&str]) {
    assert_eq!(wp343_refused(tag, files, tus), causes);
}

/// A read-only header opens `legacy` after the directive, which then has nothing to name
/// but `acme`. `stays` is written in full (WP-1045).
#[test]
fn a_directive_before_a_late_root_reopening_names_the_new_namespace() {
    let files = [
        ("dep/late.h", "namespace legacy { inline int stays() { return 2; } }\n"),
        (
            "a.cpp",
            "namespace legacy { int moves() { return 1; } }\nusing namespace legacy;\n\
             #include \"dep/late.h\"\nint user() { return moves() + stays(); }\n",
        ),
    ];
    let written = [
        "+using namespace ::acme;\n",
        "+int user() { return ::acme::moves() + legacy::stays(); }\n",
    ];
    wp343_published("old-leg-late-root", &files, &["a.cpp"], &written);
}

/// The same with another overload in the file: without the old name in the directive the
/// call finds that one, and parses.
#[test]
fn late_root_reopening_is_a_conflict() {
    assert_nominee_refused(
        "old-leg-late-overload",
        &[
            ("dep/late.h", "namespace legacy { inline int stays(int) { return 2; } }\n"),
            (
                "a.cpp",
                "namespace legacy { int moves() { return 1; } }\nusing namespace legacy;\n\
                 #include \"dep/late.h\"\nint stays(long) { return 30; }\n\
                 int user() { return moves() + stays(1); }\n",
            ),
        ],
        &["a.cpp"],
        &["parse_expected_namespace_name a.cpp:2"],
    );
}

#[test]
fn late_nested_reopening_is_a_conflict() {
    assert_nominee_refused(
        "old-leg-late-nested",
        &[
            ("dep/root.h", "namespace legacy { int root_stays(); }\n"),
            ("dep/late.h", "namespace legacy::inner { inline int stays(int) { return 2; } }\n"),
            (
                "a.cpp",
                "#include \"dep/root.h\"\nnamespace legacy::inner { int moves() { return 1; } }\n\
                 using namespace ::legacy::inner;\n#include \"dep/late.h\"\n\
                 int stays(long) { return 30; }\nint user() { return moves() + stays(1); }\n",
            ),
        ],
        &["a.cpp"],
        &["parse_expected_namespace_name a.cpp:3"],
    );
}

#[test]
fn one_late_reopening_vetoes_a_shared_new_only_nomination() {
    assert_nominee_pins(
        "old-leg-late-shared",
        &[
            ("dep/late.h", "namespace legacy { inline int stays(int) { return 2; } }\n"),
            (
                "using.h",
                "namespace legacy { inline int moved() { return 2; } }\nusing namespace legacy;\n",
            ),
            (
                "a.cpp",
                "#include \"using.h\"\n#include \"dep/late.h\"\nint stays(long) { return 30; }\n\
                 int from_a() { return moved() + stays(1); }\n",
            ),
            ("b.cpp", "#include \"using.h\"\nint from_b() { return moved(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
}

#[test]
fn unguardable_reader_vetoes_the_shared_tier_zero_nomination() {
    assert_nominee_pins(
        "old-leg-shared-unwritable-pair",
        &[
            (
                "dep/old.h",
                "namespace legacy { inline namespace inner { inline int stays() { return 2; } } }\n",
            ),
            (
                "owner.h",
                "namespace legacy { namespace inner { inline int moves() { return 1; } } }\n",
            ),
            ("uses.h", "using namespace legacy::inner;\n"),
            (
                "a.cpp",
                "#include \"dep/old.h\"\n#include \"uses.h\"\n#include \"owner.h\"\n\
                 int from_a() { return moves() + stays(); }\n",
            ),
            (
                "b.cpp",
                "#include \"owner.h\"\n#include \"uses.h\"\nint from_b() { return moves(); }\n",
            ),
        ],
        &["a.cpp", "b.cpp"],
    );
}

#[test]
fn shared_macro_directive_falls_back_per_use() {
    let (patch, _, summary, clang) = wp361_run_soft(
        "old-leg-shared-macro-fallback",
        &[
            ("dep/old.h", "namespace legacy { inline int stays() { return 2; } }\n"),
            (
                "using.h",
                "#include \"dep/old.h\"\nnamespace legacy { inline int moved() { return 1; } }\n\
                 #define USE_LEGACY using namespace legacy;\nUSE_LEGACY\n",
            ),
            ("a.cpp", "#include \"using.h\"\nint from_a() { return moved() + stays(); }\n"),
            ("b.cpp", "#include \"using.h\"\nint from_b() { return moved() + stays(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
        &[],
    );
    assert!(clang.is_empty(), "{clang:?}\n{patch}");
    assert_eq!(round_sites(&summary, 1, "directive_visibility_unknown"), 0, "{summary:?}");
    assert_eq!(patch.matches("return ::acme::moved() + stays();").count(), 2, "{patch}");
}

#[test]
fn sole_unwritable_pair_is_a_conflict() {
    let causes = wp343_refused(
        "old-leg-sole-unwritable-fallback",
        &[
            (
                "dep/old.h",
                "namespace legacy { inline namespace inner { inline int stays() { return 2; } } }\n",
            ),
            (
                "owner.h",
                "namespace legacy { namespace inner { inline int moves() { return 1; } } }\n",
            ),
            ("uses.h", "using namespace legacy::inner;\n"),
            (
                "a.cpp",
                "#include \"dep/old.h\"\n#include \"uses.h\"\n#include \"owner.h\"\n\
                 int from_a() { return moves() + stays(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert_eq!(causes, ["sema_undeclared_var_use a.cpp:4"]);
}
