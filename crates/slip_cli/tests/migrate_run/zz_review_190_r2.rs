//! Review probes, round 2: shared unwritable pairs and late reopenings.
use super::*;
use wp361_dir_residue::{round_sites, wp361_run_soft};

fn zz_show2(tag: &str, run: &(String, Value, Value, Vec<String>)) {
    let (patch, report, summary, clang) = run;
    eprintln!(
        "=== {tag}\n--- patch\n{patch}\n--- report {report:?}\n--- clang {clang:?}\n\
         --- visibility_unknown r1 {} pins {:?} plan {:?}\n--- summary {summary:?}",
        round_sites(summary, 1, "directive_visibility_unknown"),
        get_u64(summary, "pins_added"),
        get_str(summary, "plan_state"),
    );
}

const OLD_H: &str =
    "namespace legacy { inline namespace inner { inline int stays() { return 2; } } }\n";
const OWNER_H: &str = "namespace legacy { namespace inner { inline int moves() { return 1; } } }\n";
const USES_H: &str = "using namespace legacy::inner;\n";
const A_CPP: &str = "#include \"dep/old.h\"\n#include \"uses.h\"\n#include \"owner.h\"\n\
                     int from_a() { return moves() + stays(); }\n";

/// The PR's unguardable shared fixture, but with NO reader able to retarget:
/// both readers keep the old nominee visible (both include dep/old.h first).
/// The veto exists to stop another reader's new-only edit; here there is none.
/// Prints the outcome; fails only on a clang-rejected image or a WRONG verdict.
#[test]
fn zz_shared_unwritable_pair_with_no_retarget_anywhere() {
    let b = "#include \"dep/old.h\"\n#include \"uses.h\"\n#include \"owner.h\"\n\
             int from_b() { return moves() + stays(); }\n";
    let run = wp361_run_soft(
        "zz-shared-unwritable-no-retarget",
        &[("dep/old.h", OLD_H), ("owner.h", OWNER_H), ("uses.h", USES_H), ("a.cpp", A_CPP), ("b.cpp", b)],
        &["a.cpp", "b.cpp"],
        &[],
    );
    zz_show2("zz-shared-unwritable-no-retarget", &run);
    let (patch, report, _, clang) = &run;
    assert!(clang.is_empty(), "{clang:?}\n{patch}");
    if !matches!(report, Value::Null) && get_str(report, "verdict") == Some("verified") {
        wp343_verified("zz-shared-unwritable-no-retarget", report, patch);
    }
}

/// Same unwritable reading with a single reader: the sole reading keeps the
/// per-use fallback (contrast for the shared case above).
#[test]
fn zz_sole_unwritable_pair_falls_back_per_use() {
    let run = wp361_run_soft(
        "zz-sole-unwritable",
        &[("dep/old.h", OLD_H), ("owner.h", OWNER_H), ("uses.h", USES_H), ("a.cpp", A_CPP)],
        &["a.cpp"],
        &[],
    );
    zz_show2("zz-sole-unwritable", &run);
    let (patch, report, summary, clang) = &run;
    assert!(clang.is_empty(), "{clang:?}\n{patch}");
    // spec/migrate.md: an unwritable sole reading takes the per-use fallback.
    assert_eq!(round_sites(summary, 1, "directive_visibility_unknown"), 0, "{summary:?}");
    if !matches!(report, Value::Null) && get_str(report, "verdict") == Some("verified") {
        wp343_verified("zz-sole-unwritable", report, patch);
    }
}

/// A late reopening that declares NO stayer (an empty `namespace legacy {}`
/// after the directive). Kiln withholds the whole-rename certificate because
/// a later opening exists; prints whether the plan pins (fail closed) or
/// retargets. Fails only on clang rejection.
#[test]
fn zz_late_empty_reopening() {
    let run = wp361_run_soft(
        "zz-late-empty",
        &[
            ("dep/late.h", "namespace legacy { }\n"),
            (
                "a.cpp",
                "namespace legacy { int moves() { return 1; } }\nusing namespace legacy;\n\
                 #include \"dep/late.h\"\nint user() { return moves(); }\n",
            ),
        ],
        &["a.cpp"],
        &[],
    );
    zz_show2("zz-late-empty", &run);
    let (patch, report, _, clang) = &run;
    assert!(clang.is_empty(), "{clang:?}\n{patch}");
    if !matches!(report, Value::Null) && get_str(report, "verdict") == Some("verified") {
        wp343_verified("zz-late-empty", report, patch);
    }
}

/// Owned late reopening that moves too (both openings owned, all moving):
/// Kiln should certify the whole rename and the directive should retarget.
#[test]
fn zz_late_owned_moving_reopening_retargets() {
    let run = wp361_run_soft(
        "zz-late-owned-moving",
        &[
            ("late.h", "namespace legacy { inline int also_moves() { return 3; } }\n"),
            (
                "a.cpp",
                "namespace legacy { int moves() { return 1; } }\nusing namespace legacy;\n\
                 #include \"late.h\"\nint user() { return moves() + also_moves(); }\n",
            ),
        ],
        &["a.cpp"],
        &[],
    );
    zz_show2("zz-late-owned-moving", &run);
    let (patch, report, _, clang) = &run;
    assert!(clang.is_empty(), "{clang:?}\n{patch}");
    if !matches!(report, Value::Null) && get_str(report, "verdict") == Some("verified") {
        wp343_verified("zz-late-owned-moving", report, patch);
    }
}

/// A macro-spelled directive in a header read by two TUs: the shared pair is
/// unwritable in both readings and no reader can rewrite its nomination, so
/// it must keep the per-use fallback (no visibility refusal, no pins).
#[test]
fn zz_shared_macro_directive_falls_back_per_use() {
    let using = "#include \"dep/old.h\"\nnamespace legacy { inline int moved() { return 1; } }\n\
                 #define USE_LEGACY using namespace legacy;\nUSE_LEGACY\n";
    let run = wp361_run_soft(
        "zz-shared-macro",
        &[
            ("dep/old.h", "namespace legacy { inline int stays() { return 2; } }\n"),
            ("using.h", using),
            ("a.cpp", "#include \"using.h\"\nint from_a() { return moved() + stays(); }\n"),
            ("b.cpp", "#include \"using.h\"\nint from_b() { return moved() + stays(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
        &[],
    );
    zz_show2("zz-shared-macro", &run);
    let (patch, report, summary, clang) = &run;
    assert!(clang.is_empty(), "{clang:?}\n{patch}");
    // spec/migrate.md: a macro-spelled nomination takes the per-use fallback.
    assert_eq!(round_sites(summary, 1, "directive_visibility_unknown"), 0, "{summary:?}");
    assert!(patch.contains("::acme::moved()"), "{patch}");
    if !matches!(report, Value::Null) && get_str(report, "verdict") == Some("verified") {
        wp343_verified("zz-shared-macro", report, patch);
    }
}
