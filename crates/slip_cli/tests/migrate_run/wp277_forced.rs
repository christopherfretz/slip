//! WP-277: forced proposals (`SLIP_FORCE_PROPOSE`), a measurement switch off
//! by default. With it the planner writes what it already computed where it
//! would refuse (a refused written name with its spelling, a cut or wrap
//! whose closing rule failed) and pins nothing for it; only what verify and
//! the judges refute is pinned. `SLIP_FORCE_REPIN_ROUNDS=0` stops after the
//! first round's image; `SLIP_FORCE_REFUTED` names the sites planned as
//! without the switch. The summary's `forced` object counts the forced sites
//! by class and the floor of sites with no candidate.
use super::wp256_observed_unit::{LEGACY, SCOPE_ARM, USES, moved, run_env};
use super::wp259_image_lookup as wp259;
use super::wp438_judge::run_with_env;
use super::*;

/// Step 1: the forced image of one round.
const STEP1: &[(&str, &str)] = &[("SLIP_FORCE_PROPOSE", "1"), ("SLIP_FORCE_REPIN_ROUNDS", "0")];

fn forced(summary: &Value) -> &Value {
    get_field(summary, "forced").unwrap_or_else(|| panic!("no `forced`: {summary:?}"))
}

/// The last round's forced sites of `class`.
fn forced_final(summary: &Value, class: &str) -> Option<u64> {
    get_u64(get_field(forced(summary), "final")?, class)
}

/// The last round's forced sites, `(class, path, lo, hi)`.
fn forced_sites(summary: &Value) -> Vec<(String, String, u64, u64)> {
    let rounds = get_field(summary, "rounds").and_then(Value::as_array).unwrap();
    let last = get_field(rounds.last().unwrap(), "forced").unwrap();
    get_field(last, "sites")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(|site| {
            (
                get_str(site, "class").unwrap().to_owned(),
                get_str(site, "path").unwrap().to_owned(),
                get_u64(site, "lo").unwrap(),
                get_u64(site, "hi").unwrap(),
            )
        })
        .collect()
}

fn pinned(summary: &Value, class: &str) -> Option<u64> {
    let census = get_field(summary, "stayer_census")?;
    get_u64(get_field(census, "pinned_by_class")?, class)
}

/// Off by default: no `forced` object, and the refused admission pins as
/// on main (`wp259_position_builtin_admission_pins_without_a_judge`).
#[test]
fn wp277_switch_off_reports_nothing_forced() {
    let root = test_root("wp277-off");
    let additional = [("memory.h", wp259::MIXED)];
    let summary =
        run_with_env(&root, "0", wp259::SOURCE, wp259::POLICY, &additional, &[], &[]);
    assert!(get_field(&summary, "forced").is_none(), "{summary:?}");
    assert_eq!(pinned(&summary, wp259::CLASS), Some(1), "{summary:?}");
}

/// A refused admission whose spelling the planner computed is written with
/// it and pins nothing; listed as refuted, it refuses and pins as on main.
#[test]
fn wp277_forces_a_refused_admission_until_refuted() {
    let root = test_root("wp277-admission");
    let additional = [("memory.h", wp259::MIXED)];
    let summary =
        run_with_env(&root, "0", wp259::SOURCE, wp259::POLICY, &additional, &[], STEP1);
    eprintln!("forced: {:?}", forced(&summary));
    assert_eq!(forced_final(&summary, wp259::CLASS), Some(1), "{summary:?}");
    assert_eq!(pinned(&summary, wp259::CLASS), None, "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("acme::Base"), "{patch}");

    let sites = forced_sites(&summary);
    let refuted = root.join("refuted.tsv");
    let rows: String =
        sites.iter().map(|(_, path, lo, hi)| format!("{path}\t{lo}\t{hi}\n")).collect();
    fs::write(&refuted, rows).unwrap();
    let again = test_root("wp277-admission-refuted");
    let tsv = refuted.to_string_lossy().into_owned();
    let env = [STEP1[0], STEP1[1], ("SLIP_FORCE_REFUTED", tsv.as_str())];
    let summary = run_with_env(&again, "0", wp259::SOURCE, wp259::POLICY, &additional, &[], &env);
    assert_eq!(forced_final(&summary, wp259::CLASS), None, "{summary:?}");
    assert_eq!(pinned(&summary, wp259::CLASS), Some(1), "{summary:?}");
}

/// A cut A8's closing rule refuses (the scope arm's command reads the
/// namespace with another witness) is written as proposed; the forced
/// image compiles in both configurations (`run_env` compiles them).
#[test]
fn wp277_forces_a_cut_the_closing_rule_refused() {
    let header = format!("{SCOPE_ARM}{LEGACY}");
    let units = [
        ("first", format!("#include \"h.h\"\nint first() {USES}"), "-UA6_SCOPE"),
        ("second", format!("#include \"h.h\"\nint second() {USES}"), "-DA6_SCOPE"),
    ];
    let stays = "stay legacy::stay()\n";
    let off = run_env("wp277-cut-off", &header, &units, stays, &[]);
    let on = run_env("wp277-cut-on", &header, &units, stays, STEP1);
    eprintln!("off: {:?}\non: {:?}", off.report, forced(&on.report));
    eprintln!("off patch:\n{}\non patch:\n{}", off.patch, on.patch);
    assert!(!moved(&off.patch), "{}", off.patch);
    assert!(moved(&on.patch), "{}", on.patch);
}
