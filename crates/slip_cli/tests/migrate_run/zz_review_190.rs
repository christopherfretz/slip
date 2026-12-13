//! Review probes for the retained leg of a paired using-directive.
use super::*;

fn zz_show(tag: &str, patch: &str, report: &Value, summary: &Value) {
    eprintln!("=== {tag}\n--- patch\n{patch}\n--- report {report:?}\n--- summary {summary:?}");
}

/// The old root is undeclared at the directive in the image, but a read-only
/// header reopens it after the directive, and an unqualified call finds the
/// stayer through the directive over a worse global overload. Dropping the
/// old leg without respelling the call would silently bind `::stays(long)`.
#[test]
fn zz_late_reopened_stayer_with_global_overload_keeps_its_binding() {
    let (patch, report, summary) = wp343_run_edited(
        "zz-late-overload",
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
        false,
    );
    zz_show("zz-late-overload", &patch, &report, &summary);
    let verified = get_str(&report, "verdict") == Some("verified");
    let retargeted = patch.contains("\n+using namespace ::acme;\n");
    if verified && retargeted {
        assert!(patch.contains("legacy::stays(1)"), "WRONG: binding of stays(1) lost\n{patch}");
    }
}

/// Same shape without the overload: the stayer is found only through the
/// directive, after the old root is reopened by a later read-only include.
#[test]
fn zz_late_reopened_stayer_found_through_the_directive() {
    let (patch, report, summary) = wp343_run_edited(
        "zz-late-stayer",
        &[
            ("dep/late.h", "namespace legacy { inline int stays() { return 2; } }\n"),
            (
                "a.cpp",
                "namespace legacy { int moves() { return 1; } }\nusing namespace legacy;\n\
                 #include \"dep/late.h\"\nint user() { return moves() + stays(); }\n",
            ),
        ],
        &["a.cpp"],
        false,
    );
    zz_show("zz-late-stayer", &patch, &report, &summary);
    if get_str(&report, "verdict") == Some("verified") {
        wp343_verified("zz-late-stayer", &report, &patch);
    }
}

/// Nested nominee: the old root stays visible, only `legacy::inner` is absent
/// at the directive; a later read-only header reopens `legacy::inner`.
#[test]
fn zz_nested_late_reopened_stayer_with_global_overload() {
    let (patch, report, summary) = wp343_run_edited(
        "zz-nested-late",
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
        false,
    );
    zz_show("zz-nested-late", &patch, &report, &summary);
    let verified = get_str(&report, "verdict") == Some("verified");
    if verified && patch.contains("\n+using namespace ::acme::inner;\n") {
        assert!(patch.contains("legacy::inner::stays(1)") || patch.contains("inner::stays(1)"),
            "WRONG: binding of stays(1) lost\n{patch}");
    }
}

/// Header directive with two observers: a.cpp reopens the old root in a
/// read-only header AFTER including the directive's header, b.cpp never does.
/// Both see the old root absent at the directive.
#[test]
fn zz_header_observers_both_absent_one_reopens_later() {
    let (patch, report, summary) = wp343_run_edited(
        "zz-header-late",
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
        false,
    );
    zz_show("zz-header-late", &patch, &report, &summary);
    let verified = get_str(&report, "verdict") == Some("verified");
    if verified && patch.contains("\n+using namespace ::acme;\n") {
        assert!(patch.contains("legacy::stays(1)"), "WRONG: binding of stays(1) lost\n{patch}");
    }
}

/// Plan/verify convergence for the new-only retarget: when the old nominee is
/// absent at the directive but reopened later in the same TU (a read-only
/// stayer), the retarget drops a nomination verify still requires
/// (`removed <using_directive legacy>`), so verify rejects the image
/// (`mismatch`). Fail closed instead: refuse/pin, or emit an image verify
/// accepts. FAILS at the reviewed head.
#[test]
fn zz_retarget_with_old_root_reopened_later_is_verified_or_refused() {
    let (patch, report, summary) = wp343_run_edited(
        "zz-late-converge",
        &[
            ("dep/late.h", "namespace legacy { inline int stays() { return 2; } }\n"),
            (
                "a.cpp",
                "namespace legacy { int moves() { return 1; } }\nusing namespace legacy;\n\
                 #include \"dep/late.h\"\nint user() { return moves() + stays(); }\n",
            ),
        ],
        &["a.cpp"],
        false,
    );
    zz_show("zz-late-converge", &patch, &report, &summary);
    if !matches!(report, Value::Null) {
        wp343_verified("zz-late-converge", &report, &patch);
    }
}
