//! WP-277: forced proposals (`SLIP_FORCE_PROPOSE`), a measurement switch off
//! by default. With it the planner writes what it already computed where it
//! would refuse (a refused written name with its spelling, a cut or wrap
//! whose closing rule failed) and pins nothing for it; only what verify and
//! the judges refute is pinned. `SLIP_FORCE_REPIN_ROUNDS=0` stops after the
//! first round's image; `SLIP_FORCE_REFUTED` names the sites planned as
//! without the switch. The summary's `forced` object counts the forced sites
//! by class and the floor of sites with no candidate.
use super::wp256_observed_unit::run_env;
use super::wp259_image_lookup as wp259;
use super::wp438_judge::run_with_env;
use super::*;

/// Step 1: the forced image of one round.
const STEP1: &[(&str, &str)] = &[("SLIP_FORCE_PROPOSE", "1"), ("SLIP_FORCE_REPIN_ROUNDS", "0")];

/// Step 2: refuted sites pinned and re-planned, up to the round budget.
const STEP2: &[(&str, &str)] = &[("SLIP_FORCE_PROPOSE", "1")];

fn forced(summary: &Value) -> &Value {
    get_field(summary, "forced").unwrap_or_else(|| panic!("no `forced`: {summary:?}"))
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
    let summary = run_with_env(&root, "0", wp259::SOURCE, wp259::POLICY, &additional, &[], &[]);
    assert!(get_field(&summary, "forced").is_none(), "{summary:?}");
    assert_eq!(pinned(&summary, wp259::CLASS), Some(1), "{summary:?}");
}

/// The forced sites of class `class` in any round, `(path, lo, hi)`.
fn forced_sites_of(summary: &Value, class: &str) -> Vec<(String, u64, u64)> {
    let rounds = get_field(summary, "rounds").and_then(Value::as_array).unwrap();
    let mut out: Vec<(String, u64, u64)> = rounds
        .iter()
        .filter_map(|round| get_field(get_field(round, "forced")?, "sites")?.as_array())
        .flatten()
        .filter(|site| get_str(site, "class") == Some(class))
        .map(|site| {
            let path = get_str(site, "path").unwrap().to_owned();
            (path, get_u64(site, "lo").unwrap(), get_u64(site, "hi").unwrap())
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The edit forced: the admission the image lookup refuses
/// (`spell_rejected:admit_image_lookup_failed`, which main pins in round 2,
/// `wp259_position_builtin_admission_pins_without_a_judge`) is written with
/// the planner's spelling and pins nothing. Expected: the site is reported
/// forced, nothing of its class is pinned and `Base` moves (spelled
/// `::acme::Base`). Listed in `SLIP_FORCE_REFUTED`, it refuses and pins as on
/// main.
#[test]
fn wp277_forces_a_refused_admission_until_refuted() {
    let root = test_root("wp277-admission");
    let additional = [("memory.h", wp259::MIXED)];
    let summary = run_with_env(&root, "0", wp259::SOURCE, wp259::POLICY, &additional, &[], STEP2);
    let sites = forced_sites_of(&summary, wp259::CLASS);
    assert_eq!(sites.len(), 1, "{:?}", forced(&summary));
    assert_eq!(pinned(&summary, wp259::CLASS), None, "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("::acme::Base b;"), "{patch}");

    let refuted = root.join("refuted.tsv");
    let rows: String = sites.iter().map(|(path, lo, hi)| format!("{path}\t{lo}\t{hi}\n")).collect();
    fs::write(&refuted, rows).unwrap();
    let again = test_root("wp277-admission-refuted");
    let tsv = refuted.to_string_lossy().into_owned();
    let env = [STEP2[0], ("SLIP_FORCE_REFUTED", tsv.as_str())];
    let summary = run_with_env(&again, "0", wp259::SOURCE, wp259::POLICY, &additional, &[], &env);
    assert!(forced_sites_of(&summary, wp259::CLASS).is_empty(), "{:?}", forced(&summary));
    assert_eq!(pinned(&summary, wp259::CLASS), Some(1), "{summary:?}");
}

/// Shape 2 of the forced verify tests (`wrong-images/wp277/cut-in-closing-group`):
/// an opening whose closing brace sits in a conditional group, `#ifdef EARLY
/// } namespace legacy { #endif`, with a stayer before the group and a mover
/// after it. The edit forced would be the cut at the reopening inside the
/// group, which `first` (-DEARLY) reads and `second` (which defines `tail`)
/// does not; each edited command compiles and the link fails, which only
/// verify's cross-command agreement sees (the wrong-image test). Expected:
/// the cut has no answer to force (`placement_refused` `cut:refused_live`),
/// so the header's block refuses with no candidate (`include_split`) with the
/// switch on as off, and nothing moves.
const CLOSING_GROUP: &str = "namespace legacy {\ninline int stay() { return 2; }\n#ifdef EARLY\n}\n\
                             namespace legacy {\n#endif\nint tail();\n}\n";

#[test]
fn wp277_cut_in_a_closing_group_stays_refused() {
    let units = [
        (
            "first",
            "#include \"h.h\"\nint first() { return legacy::stay() + legacy::tail(); }\n"
                .to_owned(),
            "-DEARLY",
        ),
        ("second", "#include \"h.h\"\nint legacy::tail() { return 2; }\n".to_owned(), ""),
    ];
    let stays = "stay legacy::stay()\n";
    let off = run_env("wp277-group-off", CLOSING_GROUP, &units, stays, &[]);
    assert!(off.patch.is_empty(), "{}", off.patch);
    let on = run_env("wp277-group-on", CLOSING_GROUP, &units, stays, STEP1);
    assert!(on.patch.is_empty(), "{}", on.patch);
    let forced = forced(&on.report);
    let floor = get_field(forced, "placement_refused").unwrap();
    assert_eq!(get_u64(floor, "cut:refused_live"), Some(1), "{forced:?}");
    let none = get_field(get_field(forced, "no_candidate").unwrap(), "include_split");
    assert!(none.and_then(|c| get_u64(c, "sites")).is_some_and(|n| n > 0), "{forced:?}");
}
