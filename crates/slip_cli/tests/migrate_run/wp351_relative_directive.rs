//! WP-351 (`spec/landed/migrate/WP-351.md`): a paired directive whose target is
//! written relative to another directive (`using namespace legacy;` then `using
//! namespace sys;`, `sys` found through the first) is written from the global
//! namespace and paired, so every nomination is kept. Each fixture runs end to end
//! with real `clang++` on every post-image and `slip verify` on every edited
//! observer ([`wp343_run`]); `static_assert`s on return types make a lookup that
//! resolves differently in the image a Clang rejection.
use super::*;

/// The read-only part of `legacy`, `legacy::sys` and `legacy::sys::fs` that stays.
const DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";

/// The owned part of `legacy` and `legacy::sys` that moves.
const OWN: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
    namespace sys { int moving_sys(); }\n}\n";

/// The definitions of [`OWN`]'s movers.
const DEFS: &str = "namespace legacy { int owned_fn() { return 1; } namespace sys { int moving_sys() { return 2; } } }\n";

/// The patch writes `lines` as consecutive added lines.
fn added(patch: &str, lines: &[&str]) -> bool {
    let block: String = lines.iter().map(|l| format!("\n+{l}")).collect();
    patch.contains(&format!("{block}\n"))
}

/// The review's repro (`lib/Support` shape: `CommandLine.cpp`, `Process.cpp`, ...): a
/// translation-unit directive followed by a directive whose target is written
/// relative to it. Both nominees keep a part on each side. The follower's target
/// is written from the global namespace (Kiln's nominee: `legacy::sys`), so it no
/// longer follows the first directive's image, and both are paired.
#[test]
fn wp351_relative_directive_after_a_tu_directive_is_written_from_the_root() {
    let (patch, report) = wp343_run(
        "relative",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN),
            (
                "a.cpp",
                &format!(
                    "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n{DEFS}\
                     int user() {{ return owned_fn() + dep_anchor() + stays_sys() + moving_sys(); }}\n"
                ),
            ),
        ],
        &["a.cpp"],
    );
    assert!(
        patch.contains("\n using namespace legacy;\n-using namespace sys;\n")
            && added(
                &patch,
                &[
                    "using namespace ::acme;",
                    "using namespace ::legacy::sys;",
                    "using namespace ::acme::sys;",
                ]
            ),
        "{patch}"
    );
    // Every use through the directives is served by the pairs.
    assert!(
        patch.contains(
            " int user() { return owned_fn() + dep_anchor() + stays_sys() + moving_sys(); }"
        ),
        "{patch}"
    );
    wp343_verified("relative", &report, &patch);
}

/// A nested relative target (`using namespace sys::fs;` found through `legacy`),
/// whose nominee `legacy::sys::fs` keeps a part on each side: the whole name is
/// written from the global namespace.
#[test]
fn wp351_nested_relative_target_is_written_from_the_root() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { namespace fs { int moving_fs(); } }\n}\n";
    let (patch, report) = wp343_run(
        "nested",
        &[
            ("dep/keep.h", DEP),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys::fs;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace sys { namespace fs { int moving_fs() { return 3; } } } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_fs() + moving_fs(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(
        added(
            &patch,
            &[
                "using namespace ::acme;",
                "using namespace ::legacy::sys::fs;",
                "using namespace ::acme::sys::fs;",
            ]
        ),
        "{patch}"
    );
    wp343_verified("nested", &report, &patch);
}

/// Both directives in a header: written once for the file, over both includers
/// (one defines the movers, one only uses stayers).
#[test]
fn wp351_relative_directive_in_a_header_is_written_for_every_includer() {
    let (patch, report) = wp343_run(
        "header",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN),
            (
                "uses.h",
                "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n",
            ),
            (
                "a.cpp",
                &format!(
                    "#include \"uses.h\"\n{DEFS}\
                     int user() {{ return owned_fn() + stays_sys() + moving_sys(); }}\n"
                ),
            ),
            ("b.cpp", "#include \"uses.h\"\nint user2() { return dep_anchor() + stays_sys(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
    assert!(
        patch.contains(
            "--- uses.h\n+++ uses.h\n@@ -1,4 +1,6 @@\n #pragma once\n #include \"own.h\"\n \
             using namespace legacy;\n-using namespace sys;\n+using namespace ::acme;\n\
             +using namespace ::legacy::sys;\n+using namespace ::acme::sys;\n"
        ),
        "{patch}"
    );
    wp343_verified("header", &report, &patch);
}

/// A chain of three directives, each found through the one before it: every
/// follower is written from the global namespace and paired.
#[test]
fn wp351_chain_of_three_relative_directives() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { int moving_sys(); namespace fs { int moving_fs(); } }\n}\n";
    let (patch, report) = wp343_run(
        "chain",
        &[
            ("dep/keep.h", DEP),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n\
                 using namespace fs;\n\
                 namespace legacy { int owned_fn() { return 1; } namespace sys { \
                 int moving_sys() { return 2; } namespace fs { int moving_fs() { return 3; } } } }\n\
                 int user() { return owned_fn() + stays_sys() + moving_sys() + stays_fs() + \
                 moving_fs(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(
        added(
            &patch,
            &[
                "using namespace ::acme;",
                "using namespace ::legacy::sys;",
                "using namespace ::acme::sys;",
                "using namespace ::legacy::sys::fs;",
                "using namespace ::acme::sys::fs;",
            ]
        ),
        "{patch}"
    );
    wp343_verified("chain", &report, &patch);
}

/// A relative target whose nominee moves whole (`legacy::io` has no stayer) is
/// retargeted by the first directive's pair, not paired: kept as written, `io`
/// finds the moved `acme::io` through `using namespace ::acme;`.
#[test]
fn wp351_relative_target_moved_whole_follows_the_pair() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace io { int moving_io(); }\n}\n";
    let (patch, report) = wp343_run(
        "whole-moved",
        &[
            ("dep/keep.h", DEP),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace io;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace io { int moving_io() { return 4; } } }\n\
                 int user() { return owned_fn() + dep_anchor() + moving_io(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(!patch.contains("::legacy::io"), "{patch}");
    wp343_verified("whole-moved", &report, &patch);
}

/// A relative target whose nominee stays whole (`legacy::sys` has no mover): it
/// is not paired, and `sys` still finds `legacy::sys` alone through both of the
/// first directive's nominations.
#[test]
fn wp351_relative_target_staying_whole_is_kept() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n}\n";
    let (patch, report) = wp343_run(
        "whole-stays",
        &[
            ("dep/keep.h", DEP),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n\
                 namespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_sys(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(!patch.contains("::acme::sys"), "{patch}");
    wp343_verified("whole-stays", &report, &patch);
}
