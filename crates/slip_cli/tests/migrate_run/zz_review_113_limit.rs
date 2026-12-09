//! Review probes, WP-368 round 1: the other half of WP-361's "The run ends":
//! growth rounds do not count, every other round does. WP-351's contested
//! header target under `--max-rounds 1`: rounds 1 and 2 grow the fallback set
//! (not counted); round 3 is the one counted round, its refusal offers a new pin
//! (`moving_sys`), and as the last round it must stop `max_rounds` after three
//! rounds. Kills two mutants the F7 test (`--max-rounds 2`) lets through:
//! `last_round` computed as `round == a.max_rounds` (ignoring growth), and
//! `growth_rounds += 1` for every continuing round.
use super::wp361_dir_residue::wp361_run_soft;
use super::*;

const DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";
const DEFS: &str = "namespace legacy { int owned_fn() { return 1; } namespace sys { int moving_sys() { return 2; } } }\n";

#[test]
fn zz_review_113_counted_rounds_still_end_the_run_after_growth() {
    let own = "#pragma once\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { int moving_sys(); }\n}\n";
    let a = format!(
        "#include \"dep/keep.h\"\n#include \"own.h\"\n#include \"uses.h\"\n{DEFS}\
         int user() {{ return owned_fn() + stays_sys() + moving_sys(); }}\n"
    );
    let (_, _, summary, _) = wp361_run_soft(
        "zz-r113-limit1",
        &[
            ("dep/keep.h", DEP),
            ("own.h", own),
            ("uses.h", "#pragma once\nusing namespace legacy;\nusing namespace sys;\n"),
            ("a.cpp", &a),
            ("b.cpp", "#include \"own.h\"\n#include \"uses.h\"\nint user2() { return moving_sys(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
        &["--max-rounds", "1"],
    );
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!("{summary:?}") };
    let per_round =
        |key: &str| -> Vec<u64> { rounds.iter().map(|r| get_u64(r, key).unwrap_or(0)).collect() };
    eprintln!("OUTCOME {summary:?}");
    assert_eq!(get_u64(&summary, "max_rounds"), Some(1), "{summary:?}");
    assert_eq!(per_round("fallback_added"), [1, 1, 0], "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(3), "{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("max_rounds"), "{summary:?}");
}
