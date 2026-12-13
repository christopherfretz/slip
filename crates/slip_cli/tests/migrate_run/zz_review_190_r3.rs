//! Review probes, round 3: what the two new fallback tests' runs produce.
use super::*;
use wp361_dir_residue::{round_sites, wp361_run_soft};

fn show(tag: &str, run: &wp361_dir_residue::SoftRun) {
    let (patch, report, summary, clang) = run;
    eprintln!("== {tag}\nclang={clang:?}\npatch:\n{patch}\nverdict={:?}", get_str(report, "verdict"));
    eprintln!("plan_state={:?}", get_str(summary, "plan_state"));
    if let Some(Value::Array(rounds)) = get_field(summary, "rounds") {
        for (i, r) in rounds.iter().enumerate() {
            eprintln!("round {}: {:?}", i + 1, get_field(r, "sites_by_reason"));
        }
    }
    let _ = round_sites(summary, 1, "directive_visibility_unknown");
}

#[test]
fn zz_sole_unwritable_pair_shows_its_fallback() {
    let run = wp361_run_soft(
        "zz-r3-sole",
        &[
            ("dep/old.h", "namespace legacy { inline namespace inner { inline int stays() { return 2; } } }\n"),
            ("owner.h", "namespace legacy { namespace inner { inline int moves() { return 1; } } }\n"),
            ("uses.h", "using namespace legacy::inner;\n"),
            (
                "a.cpp",
                "#include \"dep/old.h\"\n#include \"uses.h\"\n#include \"owner.h\"\n\
                 int from_a() { return moves() + stays(); }\n",
            ),
        ],
        &["a.cpp"],
        &[],
    );
    show("sole", &run);
    // The run is a refused plan (round 1 inline_view), not a per-use fallback:
    // the permanent test's asserts (no directive_visibility_unknown, no Clang
    // failure) also hold for any refused plan with an empty patch.
    assert_eq!(get_str(&run.2, "plan_state"), Some("refused"), "{:?}", run.2);
    assert!(run.0.trim().is_empty(), "{}", run.0);
    assert_eq!(round_sites(&run.2, 1, "inline_view"), 1, "{:?}", run.2);
}

#[test]
fn zz_shared_macro_shows_its_fallback() {
    let run = wp361_run_soft(
        "zz-r3-macro",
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
    show("macro", &run);
}
