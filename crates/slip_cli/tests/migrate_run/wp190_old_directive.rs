//! Projected visibility of the retained leg of a using-directive pair.
use super::*;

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
