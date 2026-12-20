//! WP-277 E1 (`SLIP_E1`), a probe switch off by default that implies forced
//! proposals. One plan by physical closure: no S4 rule, no kind 35 tie, no
//! pin a reference site's refusal offers. A reference site the planner
//! declines keeps its bytes (rung 0) and pins nothing; a written site the
//! judge refutes steps to rung 0 and pins nothing; a site refuted at rung 0
//! pins its subject. At most three judge rounds (`SLIP_E1_JUDGE_ROUNDS`
//! lowers the cap). The summary's `forced.e1` object, and each round's,
//! counts the moved shares per entity and per written declaration, the
//! rung-0 sites by decline class, and the pins by class.
use super::wp259_image_lookup as wp259;
use super::wp277_forced::{
    ADL_HOLD, forced, harness_run, nested_files, pinned, run_tu,
};
use super::wp438_judge::run_with_env;
use super::*;

/// The switch: one plan, its judge rounds.
const E1: &[(&str, &str)] = &[("SLIP_E1", "1")];

/// The switch, and no judge round's repair: the one plan's image.
const E1_PLAN: &[(&str, &str)] = &[("SLIP_E1", "1"), ("SLIP_FORCE_REPIN_ROUNDS", "0")];

/// The run's `forced.e1` object.
fn e1(summary: &Value) -> &Value {
    get_field(forced(summary), "e1").unwrap_or_else(|| panic!("no `forced.e1`: {summary:?}"))
}

fn e1_u64(summary: &Value, map: &str, key: &str) -> Option<u64> {
    get_u64(get_field(e1(summary), map)?, key)
}

/// Off by default: the same shapes report no `forced` object (the
/// switch-off tests of `wp277_forced` hold the rest).
#[test]
fn wp277_e1_switch_off_reports_nothing() {
    let files = [("h.h", ADL_HOLD), ("a.cpp", "#include \"h.h\"\nint f() { return 0; }\n")];
    let (summary, _) = run_tu("wp277-e1-off", &files, "", &[]);
    assert!(get_field(&summary, "forced").is_none(), "{summary:?}");
}

/// (a) The stay set by physical closure: the staying alias's dependent call
/// finds `adl_begin` by ordinary lookup (a kind 35 row, the `S6` tie
/// without the switch), and nothing ties it under E1: `adl_begin` moves in
/// the one plan, its hold is a fold check the judges decide, and no `S4`
/// or `S6` stayer is seeded. Census: three owned units (`adl_begin` and
/// `other` move, the alias stays), each its own written declaration.
#[test]
fn wp277_e1_a_lookup_hold_does_not_make_its_entity_stay() {
    let source = "#include \"h.h\"\nint use() { int x = 1; \
                  legacy::detail::IterOfRange<int> p = legacy::adl_begin(x); \
                  return *p + legacy::other(); }\n";
    let files = [("h.h", ADL_HOLD), ("a.cpp", source)];
    let policy = "stay legacy::detail::IterOfRange\n";
    let (summary, patch) = run_tu("wp277-e1-hold", &files, policy, E1_PLAN);
    assert_eq!(get_str(&summary, "stop_reason"), Some("forced_unverified"), "{summary:?}");
    assert!(patch.contains("acme::adl_begin(x)"), "{patch}");
    let census = get_field(&summary, "stayer_census").unwrap();
    assert_eq!(get_u64(census, "movers"), Some(2), "{census:?}");
    let rules: Vec<String> = match get_field(census, "by_rule") {
        Some(Value::Object(rules)) => rules.iter().map(|(rule, _)| rule.clone()).collect(),
        _ => Vec::new(),
    };
    assert!(rules.iter().all(|r| !r.starts_with("S4") && !r.starts_with("S6")), "{rules:?}");
    let fold = get_field(forced(&summary), "fold").unwrap();
    assert_eq!(get_u64(fold, "adl_hold:ordinary_lookup"), Some(1), "{fold:?}");

    let moved = get_field(e1(&summary), "moved_pct").unwrap();
    assert_eq!(get_str(moved, "entities"), Some("66.67"), "{moved:?}");
    assert_eq!(get_u64(moved, "entities_moved"), Some(2), "{moved:?}");
    assert_eq!(get_u64(moved, "entities_stayed"), Some(1), "{moved:?}");
    assert_eq!(get_u64(moved, "written_decls_moved"), Some(2), "{moved:?}");
    assert_eq!(get_u64(moved, "written_decls_stayed"), Some(1), "{moved:?}");
    assert_eq!(get_u64(moved, "written_decls_split"), Some(0), "{moved:?}");
    assert_eq!(get_str(moved, "written_decls"), Some("66.67"), "{moved:?}");
}

/// (c) The admission the image lookup refuses (`wp259`: without the switch
/// its refusal pins `Base`) is declined: under E1 its site keeps its bytes
/// (rung 0), counted by its decline class, and pins nothing. `Base` moves
/// in the one plan's image and `Base b;` is left as written.
#[test]
fn wp277_e1_a_declined_site_keeps_its_bytes_without_a_pin() {
    let root = test_root("wp277-e1-declined");
    let additional = [("memory.h", wp259::MIXED)];
    let summary =
        run_with_env(&root, "0", wp259::SOURCE, wp259::POLICY, &additional, &[], E1_PLAN);
    assert_eq!(get_str(&summary, "stop_reason"), Some("forced_unverified"), "{summary:?}");
    assert_eq!(e1_u64(&summary, "rung0_sites", wp259::CLASS), Some(1), "{:?}", e1(&summary));
    assert_eq!(pinned(&summary, wp259::CLASS), None, "{summary:?}");
    let pins = get_field(e1(&summary), "rung0_pins").unwrap();
    assert_eq!(pins, &Value::Object(Vec::new()), "{pins:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("namespace acme { struct Base"), "{patch}");
    assert!(!patch.contains("acme::Base b;"), "{patch}");
}

/// (d) The same site, judged: the kept `Base b;` does not resolve once
/// `Base` moves, verify refutes its reader there, and the refutation at
/// rung 0 pins the site's subject (`rung0:<class>`): `Base` stays and the
/// image verifies.
#[test]
fn wp277_e1_a_site_refuted_at_rung_0_pins_its_subject() {
    let root = test_root("wp277-e1-refuted");
    let additional = [("memory.h", wp259::MIXED)];
    let summary = run_with_env(&root, "0", wp259::SOURCE, wp259::POLICY, &additional, &[], E1);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let class = format!("rung0:{}", wp259::CLASS);
    assert_eq!(pinned(&summary, &class), Some(1), "{summary:?}");
    assert_eq!(e1_u64(&summary, "rung0_pins", wp259::CLASS), Some(1), "{:?}", e1(&summary));
    let refuted = get_field(forced(&summary), "refutation_pins").unwrap();
    assert_eq!(get_u64(refuted, &class), Some(1), "{refuted:?}");
    assert!(get_u64(e1(&summary), "judge_rounds_used").is_some_and(|n| (1..=3).contains(&n)));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("acme { struct Base"), "{patch}");
}

/// (c, d) A written site the judge refutes steps to rung 0 with no pin;
/// refuted again there, it pins its subject. The nested `ArrayRef` site of
/// `wp277_forced` (forced past `contested`) is written, refuted, kept, and
/// refuted at rung 0: its subject is pinned, `Other` moves, and the final
/// image verifies within the three judge rounds.
#[test]
fn wp277_e1_a_refuted_written_site_steps_to_rung_0_then_pins() {
    let files = nested_files();
    let tag = "wp277-e1-nested";
    let run = harness_run(tag, &files, &["aref.h"], &["a.cpp", "b.cpp", "c.cpp"], E1);
    let summary = &run.summary;
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let used = get_u64(e1(summary), "judge_rounds_used").unwrap();
    assert!((2..=3).contains(&used), "{:?}", e1(summary));
    assert_eq!(get_u64(e1(summary), "judge_round_cap"), Some(3));
    assert!(get_u64(e1(summary), "refuted_to_rung0").is_some_and(|n| n >= 1), "{summary:?}");
    assert_eq!(e1_u64(summary, "rung0_pins", "contested"), Some(1), "{:?}", e1(summary));
    assert!(run.patch.contains("+  acme::Other o;"), "{}", run.patch);
    run.assert_final_verified(tag);
}

/// (d) The judge-round cap: with one judge round allowed, the first
/// rejected image is published as judged (`forced_unverified`), its
/// refutations unrepaired.
#[test]
fn wp277_e1_the_judge_round_cap_publishes_the_last_judged_image() {
    let files = nested_files();
    let env = [E1[0], ("SLIP_E1_JUDGE_ROUNDS", "1")];
    let run = harness_run("wp277-e1-cap", &files, &["aref.h"], &["a.cpp", "b.cpp", "c.cpp"], &env);
    let summary = &run.summary;
    assert_eq!(get_str(summary, "stop_reason"), Some("forced_unverified"), "{summary:?}");
    assert_eq!(get_u64(e1(summary), "judge_rounds_used"), Some(1), "{:?}", e1(summary));
    assert_eq!(get_u64(e1(summary), "judge_round_cap"), Some(1), "{:?}", e1(summary));
    assert_eq!(get_u64(e1(summary), "refuted_to_rung0"), Some(0), "{:?}", e1(summary));
}
