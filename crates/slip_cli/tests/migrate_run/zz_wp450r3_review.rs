//! Round 3 review probes for the stringized guard's fallback
//! (`spec/landed/migrate/WP-450.md`): when the exact check cannot clear a
//! planned stringized split, the run pins the edit's subjects (never
//! `pin_none`), converges, and the image verifies and behaves. One twin of
//! the unparsable `static_assert` image per path that skips the check.
use super::zz_wp450r2_review::{
    LOOKUP, MOVE, Outcome, UNRELATED, converged, drive, pinned_stringized,
};
use super::*;

const STATIC_ASSERT: &str = "template <unsigned long N> constexpr int len_is_15() { static_assert(N == 15); return 0; }\n\
     #define EXPECT(expr) ((expr) + len_is_15<sizeof(#expr)>())\n";
const SA_MAIN: &str = "int main() { return EXPECT(detail::f(S{})) - 1 + marker_8; }\n";

fn round_pins(o: &Outcome) -> Vec<u64> {
    get_field(&o.summary, "rounds")
        .and_then(Value::as_array)
        .map(|r| r.iter().filter_map(|r| get_u64(r, "pins_added")).collect())
        .unwrap_or_default()
}

fn report(tag: &str, o: &Outcome) {
    eprintln!(
        "{tag}: RESULT code={} stop={:?} plan_state={:?} pins_by_round={:?} pinned_stringized={:?} verdict={:?} unrelated_moved={} expect_changed={}",
        o.code,
        o.stop,
        o.plan_state,
        round_pins(o),
        pinned_stringized(&o.summary),
        o.verdict,
        o.patch.contains("+namespace acme { int unrelated()"),
        o.patch.lines().any(|l| l.starts_with('+') && l.contains("EXPECT(")),
    );
}

fn moved_and_kept(tag: &str, o: &Outcome) {
    converged(tag, o);
    assert!(o.patch.contains("+namespace acme { int unrelated()"), "{tag}: {}", o.patch);
    assert!(!o.patch.lines().any(|l| l.starts_with('+') && l.contains("EXPECT(")), "{tag}: {}", o.patch);
}

/// Gated off: `--judge-rounds 0`. The planner must take the ordinary lookup
/// refusal (no split is planned), and the run converges.
#[test]
fn zz_wp450r3_static_assert_judge_off() {
    let source = format!("{MOVE}{STATIC_ASSERT}{SA_MAIN}{UNRELATED}");
    let o = drive(
        "r3-off",
        &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
        &["--judge-rounds", "0"],
    );
    report("r3-off", &o);
    moved_and_kept("r3-off", &o);
    assert_eq!(pinned_stringized(&o.summary), None, "{:?}", o.summary);
}

/// Budget spent: one judge pass, which the WP-438 dependent call refutes
/// first. The static_assert split is then unchecked and must pin.
#[test]
fn zz_wp450r3_static_assert_budget_spent_by_dependent_call() {
    let source = format!(
        "{MOVE}{STATIC_ASSERT}{SA_MAIN}{UNRELATED}\
         namespace legacy {{\ntemplate<class T> int pick(T t) {{ return int(t); }}\nint pick(int t) {{ return t; }}\n}}\n\
         template<class T> int call(T t) {{ return legacy::pick(t); }}\nint instantiate() {{ return call(42); }}\n"
    );
    let o = drive(
        "r3-budget",
        &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
        &["--judge-rounds", "1"],
    );
    report("r3-budget", &o);
    moved_and_kept("r3-budget", &o);
}

/// Budget spent by another stringized reader: two TUs, each with an
/// unparsable static_assert image, one judge pass.
#[test]
fn zz_wp450r3_static_assert_two_tus_one_pass() {
    let source = format!("{MOVE}{STATIC_ASSERT}{SA_MAIN}{UNRELATED}");
    let other = format!("{MOVE}{STATIC_ASSERT}{SA_MAIN}")
        .replace("detail", "second")
        .replace("lookup.h", "other.h")
        .replace("marker_", "other_")
        .replace("main()", "helper()")
        + "int main() { return helper(); }\n";
    let header = LOOKUP.replace("detail", "second");
    let o = drive(
        "r3-two-tus",
        &[("m.cpp", &source), ("other.cpp", &other), ("dep/lookup.h", LOOKUP), ("dep/other.h", &header)],
        &["m.cpp", "other.cpp"],
        &["--judge-rounds", "1"],
    );
    report("r3-two-tus", &o);
    moved_and_kept("r3-two-tus", &o);
    assert!(!o.patch.contains("+namespace acme::second"), "{}", o.patch);
}

/// The same unparsable argument in a header read by two TUs.
#[test]
fn zz_wp450r3_static_assert_in_a_shared_header() {
    let header = format!(
        "#pragma once\n{STATIC_ASSERT}inline int in_header() {{ return EXPECT(detail::f(S{{}})) - 1; }}\n"
    );
    let source = format!("{MOVE}#include \"h.h\"\nint main() {{ return in_header() + marker_8; }}\n{UNRELATED}");
    let other = format!("{MOVE}#include \"h.h\"\nint helper() {{ return in_header(); }}\nint main() {{ return helper(); }}\n")
        .replace("marker_", "other_");
    let o = drive(
        "r3-header",
        &[("m.cpp", &source), ("other.cpp", &other), ("h.h", &header), ("dep/lookup.h", LOOKUP)],
        &["m.cpp", "other.cpp"],
        &[],
    );
    report("r3-header", &o);
    converged("r3-header", &o);
}

/// Judge gated off by the run: a partial selection (`--only m.cpp`, a second
/// TU outside it) keeps the judge from running while the split is planned
/// (judge_enabled is only judge_rounds > 0 at plan time).
#[test]
fn zz_wp450r3_static_assert_with_a_partial_selection() {
    let source = format!("{MOVE}{STATIC_ASSERT}{SA_MAIN}{UNRELATED}");
    let other = "int plain() { return 0; }\nint main() { return plain(); }\n";
    let o = drive(
        "r3-partial",
        &[("m.cpp", &source), ("other.cpp", other), ("dep/lookup.h", LOOKUP)],
        &["m.cpp", "other.cpp"],
        &["--only", "m.cpp"],
    );
    report("r3-partial", &o);
    assert_ne!(o.stop.as_deref(), Some("pin_none"), "{:?}", o.summary);
    assert!(!o.patch.lines().any(|l| l.starts_with('+') && l.contains("EXPECT(")), "{}", o.patch);
}

/// Judge returns before its pass: another reference in the fold has a hard
/// spell refusal (a comment inside the qualifier), so the pass defers.
#[test]
fn zz_wp450r3_static_assert_with_a_hard_spell_refusal() {
    let source = format!(
        "{MOVE}{STATIC_ASSERT}{SA_MAIN}{UNRELATED}int other_ref() {{ return legacy:: /*c*/ detail::f(legacy::detail::S{{}}); }}\n"
    );
    let o = drive(
        "r3-hard-spell",
        &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
        &[],
    );
    report("r3-hard-spell", &o);
    assert_ne!(o.stop.as_deref(), Some("pin_none"), "{:?}", o.summary);
    converged("r3-hard-spell", &o);
    assert!(!o.patch.lines().any(|l| l.starts_with('+') && l.contains("EXPECT(")), "{}", o.patch);
}

/// The unparsable image in the last round: no next fold, so the whole image
/// is withheld (stop max_rounds, no overlay) rather than published unchecked.
#[test]
fn zz_wp450r3_static_assert_in_the_last_round() {
    let source = format!("{MOVE}{STATIC_ASSERT}{SA_MAIN}{UNRELATED}");
    let o = drive(
        "r3-last",
        &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
        &["--max-rounds", "1"],
    );
    report("r3-last", &o);
    assert_eq!(o.stop.as_deref(), Some("max_rounds"), "{:?}", o.summary);
    assert_eq!(get_field(&o.summary, "overlay"), Some(&Value::Null), "{:?}", o.summary);
    assert!(o.patch.is_empty(), "{}", o.patch);
}

/// Budget spent with the round cap reached at the same time: the unchecked
/// image must be withheld, not published.
#[test]
fn zz_wp450r3_unchecked_split_at_the_round_cap() {
    let source = format!(
        "{MOVE}{STATIC_ASSERT}{SA_MAIN}{UNRELATED}\
         namespace legacy {{\ntemplate<class T> int pick(T t) {{ return int(t); }}\nint pick(int t) {{ return t; }}\n}}\n\
         template<class T> int call(T t) {{ return legacy::pick(t); }}\nint instantiate() {{ return call(42); }}\n"
    );
    let o = drive(
        "r3-cap",
        &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)],
        &["m.cpp"],
        &["--judge-rounds", "1", "--max-rounds", "1"],
    );
    report("r3-cap", &o);
    assert_ne!(o.stop.as_deref(), Some("pin_none"), "{:?}", o.summary);
    assert!(!o.patch.lines().any(|l| l.starts_with('+') && l.contains("EXPECT(")), "{}", o.patch);
}

/// The argument lands twice as an expression and once stringized (more than
/// one landing asks Rule 3's rooted spelling, the target-side site of
/// `write_claims_declining`). The literal's length is checked by `sizeof`.
#[test]
fn zz_wp450r3_rooted_landing_sizeof() {
    let source = format!(
        "{MOVE}#define EXPECT(expr) ((expr) + (expr) + int(sizeof(#expr)))\n\
         int main() {{ return EXPECT(detail::f(S{{}})) - 18 + marker_8; }}\n{UNRELATED}"
    );
    let o = drive("r3-rooted-sizeof", &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"], &[]);
    report("r3-rooted-sizeof", &o);
    moved_and_kept("r3-rooted-sizeof", &o);
}

/// Same, with the literal's length checked by a static_assert (unparsable image).
#[test]
fn zz_wp450r3_rooted_landing_static_assert() {
    let source = format!(
        "{MOVE}template <unsigned long N> constexpr int len_is_15() {{ static_assert(N == 15); return 0; }}\n\
         #define EXPECT(expr) ((expr) + (expr) + len_is_15<sizeof(#expr)>())\n\
         int main() {{ return EXPECT(detail::f(S{{}})) - 2 + marker_8; }}\n{UNRELATED}"
    );
    let o = drive("r3-rooted-sa", &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"], &[]);
    report("r3-rooted-sa", &o);
    moved_and_kept("r3-rooted-sa", &o);
}

/// Control for the rooted landing: a diagnostic-only literal follows the edit.
#[test]
fn zz_wp450r3_rooted_landing_diagnostic() {
    let source = format!(
        "{MOVE}int check(int value, const char *) {{ return value; }}\n\
         #define EXPECT(expr) (check((expr), #expr) + (expr))\n\
         int main() {{ return EXPECT(detail::f(S{{}})) - 2 + marker_8; }}\n{UNRELATED}"
    );
    let o = drive("r3-rooted-diag", &[("m.cpp", &source), ("dep/lookup.h", LOOKUP)], &["m.cpp"], &[]);
    report("r3-rooted-diag", &o);
    converged("r3-rooted-diag", &o);
}
