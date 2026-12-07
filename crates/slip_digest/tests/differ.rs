//! Must-differ pairs (`spec/digest.md` §14, `spec/digest-kinds.md` §1.5,
//! `spec/landed/harness/WP-047.md`): over declared and `tu` units, the
//! keys whose units differ between the sides are exactly the `changed`,
//! `added` and `removed` lines; derived units are free unless a
//! `derived-*` line names one, or all of them are named under the
//! directive `exact derived` (`common::pairs::differ`).
//!
//! With `SLIP_DIGEST_DERIVED=report` the runner also prints, per
//! directory, the derived units that differ and no line names, as the
//! lines that would name them, and their count by kind; it still passes.

mod common;

use common::pairs;

#[test]
fn differ() {
    let report = pairs::report_mode(std::env::var_os("SLIP_DIGEST_DERIVED").as_deref());
    let outcome = common::run_collect("differ", |dir| pairs::differ_noted(dir, report));
    if report {
        eprint!("{}", pairs::report_summary(&outcome));
    }
    outcome.finish();
}

/// Kiln WP-4670 PR4 records the discarded deduction on both sides. Under
/// the relocation rule that is one aligned attempt, with no other declared,
/// derived or name findings. Kiln WP-4742 places its entries in the
/// pattern (Kiln §18.14.12), so the attempt compares equal.
#[test]
fn wp314_relocated_failed_substitution_retains_the_same_deduction_attempt() {
    let dir = common::manifest().join("tests/differ/wp314-subst-failed-relocated");
    let expect = common::expect(&dir).unwrap();
    let before = common::digest_side(&dir, common::Side::A).unwrap();
    let after = common::digest_side(&dir, common::Side::B).unwrap();
    for side in [&before, &after] {
        let attempts: Vec<_> = side
            .output
            .names
            .iter()
            .filter(|(_, name)| name.starts_with("bindings in deduction of "))
            .collect();
        assert_eq!(attempts.len(), 1, "{attempts:?}");
        assert!(side.output.causes.is_empty(), "{:?}", side.output.causes);
    }
    pairs::judge_differ(&expect, true, &before, &after).unwrap();
}
