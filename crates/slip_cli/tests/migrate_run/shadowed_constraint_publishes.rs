//! The shadowed forms must publish the right image (`G` moves and its
//! constraint is qualified), not merely keep the value: a run that moves
//! nothing keeps it too.
use super::*;

#[test]
fn shadowed_constraint_variable_is_qualified_and_published() {
    let _judge = by_digest();
    for standard in STANDARDS {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
            for (kind, src) in [("constexpr", SHADOWED_CV), ("no-eval", SHADOWED_CV_NO_EVAL)] {
                let tag = format!("trait-run-shadow-pub-{kind}-{mode}-{standard}");
                let (summary, patch) =
                    run_and_check_value(&tag, standard, src, "stay legacy::cv\n", options, 1);
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                assert!(patch.contains("requires (::legacy::cv)"), "{tag}:\n{patch}");
            }
        }
    }
}
