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

    // The second run has its own root: the listed paths are moved into it.
    let again = test_root("wp277-admission-refuted");
    let (from, to) = (root.to_string_lossy(), again.to_string_lossy());
    let refuted = root.join("refuted.tsv");
    let mut rows = String::new();
    for (path, lo, hi) in &sites {
        rows.push_str(&path.replacen(from.as_ref(), &to, 1));
        for field in [lo.to_string(), hi.to_string()] {
            rows.push('\t');
            rows.push_str(&field);
        }
        rows.push('\n');
    }
    fs::write(&refuted, rows).unwrap();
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

/// The site of the coordinator's census (a dvu pair at a using-directive's
/// `;`, rule `old_leg_unrenamed`): `t.h`'s directive in an unnamed namespace
/// has no earlier staying opening of its nominee and no certified rename, and
/// `a.cpp`'s comes after a read-only opening the projection does not answer
/// (`old_leg_unproved`; the shape of `pin_adoption.rs`'s
/// `a_pair_whose_old_leg_is_unanswered_names_old_leg_unproved`). The edit
/// forced: each pair written as the planner paired it (`using namespace
/// legacy; using namespace ::acme;`), pinning nothing. Expected: step 1
/// publishes the forced image unverified (`forced_unverified`), each site
/// reported with its class, its two subjects and verify's verdict `refuted`
/// (t.h's old leg names a namespace the image no longer has there); step 2
/// refutes `a.cpp`'s reader as a unit, pins both subjects and ends as main
/// does, with both units staying.
#[test]
fn wp277_forces_a_dvu_pair_until_verify_refutes_it() {
    let files = [
        (
            "h.h",
            "#pragma once\nnamespace legacy { struct APInt { int v; };\n\
             inline bool operator==(unsigned long, const APInt&) { return true; } }\n",
        ),
        (
            "t.h",
            "#pragma once\n#include \"h.h\"\nnamespace {\nusing namespace legacy;\n\
             inline bool f(APInt a) { return 1ul == a; }\n}\n",
        ),
        ("dep/late.h", "#pragma once\nnamespace legacy { inline int stays() { return 2; } }\n"),
        (
            "a.cpp",
            "#include \"t.h\"\n#include \"dep/late.h\"\nusing namespace legacy;\n\
             int user() { return f(APInt{1}) + stays(); }\n",
        ),
    ];
    let run = |tag: &str, env: &[(&str, &str)]| -> (Value, String) {
        let root = test_root(&format!("wp277-dvu-{tag}"));
        let src = root.join("src");
        let dep = src.join("dep");
        fs::create_dir_all(&dep).unwrap();
        for (path, text) in files {
            fs::write(src.join(path), text).unwrap();
        }
        let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp"]);
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
        for (flag, path) in [
            ("--db", cdb),
            ("--owned", src.clone()),
            ("--readonly", dep),
            ("--store", root.join("store")),
            ("--summary", root.join("summary.json")),
            ("--relative-to", src),
            ("--patch", root.join("final.patch")),
            ("--vfs", root.join("vfs.json")),
        ] {
            args.extend([OsString::from(flag), path.into()]);
        }
        let (code, out, err) = run_slip_envs(&args, Some("1"), env);
        assert_eq!(code, 0, "{tag}: {out}\n{err}");
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        (summary, fs::read_to_string(root.join("final.patch")).unwrap_or_default())
    };
    let site = |summary: &Value, round: usize| -> Vec<(String, String, String, u64)> {
        let round = &rounds_of(summary)[round];
        let sites = get_field(get_field(round, "forced").unwrap(), "sites").unwrap();
        sites
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                let path = get_str(s, "path").unwrap();
                let file = path.rsplit('/').next().unwrap().to_owned();
                let class = get_str(s, "class").unwrap().to_owned();
                let verdict = get_str(s, "verdict").unwrap_or("none").to_owned();
                (class, file, verdict, get_u64(s, "subjects").unwrap())
            })
            .collect()
    };
    let expected = vec![
        (
            "directive_visibility_unknown:old_leg_unproved".to_owned(),
            "a.cpp".to_owned(),
            "refuted".to_owned(),
            2,
        ),
        (
            "directive_visibility_unknown:old_leg_unrenamed".to_owned(),
            "t.h".to_owned(),
            "refuted".to_owned(),
            2,
        ),
    ];

    let (off, _) = run("off", &[]);
    assert!(get_field(&off, "forced").is_none(), "{off:?}");
    assert_eq!(pinned(&off, "directive_visibility_unknown"), Some(2), "{off:?}");

    let (step1, patch) = run("step1", STEP1);
    assert_eq!(get_str(&step1, "stop_reason"), Some("forced_unverified"), "{step1:?}");
    assert_eq!(site(&step1, 0), expected, "{:?}", forced(&step1));
    assert!(patch.contains("using namespace legacy; using namespace ::acme;"), "{patch}");

    let (step2, _) = run("step2", STEP2);
    assert_eq!(site(&step2, 0), expected, "{:?}", forced(&step2));
    let units = get_field(&rounds_of(&step2)[0], "forced")
        .and_then(|f| get_field(f, "refuted_units"))
        .and_then(Value::as_array)
        .map_or(0, <[Value]>::len);
    assert_eq!(units, 1, "{:?}", forced(&step2));
    assert_eq!(get_str(&step2, "stop_reason"), Some("refusal_free"), "{step2:?}");
    assert_eq!(pinned(&step2, "verify_rejected"), Some(2), "{step2:?}");
}

/// The reduced shape of `llvm/ADT/ADL.h`'s `detail::IterOfRange` (and
/// `ValueOfRange`): a dependent call in an alias template whose definition
/// finds `adl_begin` by ordinary lookup (fact kind 35, the call's candidate
/// set). Without the switch the row ties the alias and `adl_begin` to one
/// side, so a stayer at one end keeps the other. Forced proposals turn that
/// tie off; a stayer at the alias (here a policy `stay`, on the corpus a pin
/// of an earlier round) then left the row with no live route after the stay
/// fixed point, and the fold failed the whole plan (`fold_error`, `adl_hold`,
/// every command refused). Expected: with the switch the row is one proposal
/// (`forced.fold`, class `adl_hold:ordinary_lookup`, at the call): the image
/// is written with the split and the judges decide (step 2: verify rejects
/// the reader, the gate freezes it, nothing moves); without it nothing moves
/// and nothing is forced, as on main.
const ADL_HOLD: &str = "#pragma once\nnamespace legacy {\n\
                        template <class T> T *adl_begin(T &t) { return &t; }\n\
                        namespace detail {\ntemplate <class R> using IterOfRange = \
                        decltype(adl_begin(*static_cast<R *>(nullptr)));\n}\n}\n";

#[test]
fn wp277_forces_an_ordinary_lookup_hold_split_by_a_stayer() {
    let source = "#include \"h.h\"\nint use() { int x = 1; \
                  legacy::detail::IterOfRange<int> p = legacy::adl_begin(x); return *p; }\n";
    let run = |tag: &str, env: &[(&str, &str)]| -> (Value, String) {
        let root = test_root(&format!("wp277-adl-hold-{tag}"));
        fs::write(root.join("h.h"), ADL_HOLD).unwrap();
        fs::write(root.join("a.cpp"), source).unwrap();
        let policy = root.join("policy");
        fs::write(&policy, "stay legacy::detail::IterOfRange\n").unwrap();
        let cdb = write_cdb(&root, oracle::oracle().as_command_word(), &["a.cpp"]);
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
        args.extend(os(&["--closed-world", "--placement-assumptions"]));
        for (flag, path) in [
            ("--db", cdb),
            ("--owned", root.to_path_buf()),
            ("--policy", policy),
            ("--store", root.join("store")),
            ("--summary", root.join("summary.json")),
            ("--patch", root.join("final.patch")),
            ("--vfs", root.join("vfs.json")),
        ] {
            args.extend([OsString::from(flag), path.into()]);
        }
        let (code, out, err) = run_slip_envs(&args, Some("1"), env);
        assert_eq!(code, 0, "{tag}: {out}\n{err}");
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        (summary, fs::read_to_string(root.join("final.patch")).unwrap_or_default())
    };
    let fold = |summary: &Value, round: usize| -> Vec<(String, String, u64)> {
        let round = get_field(&rounds_of(summary)[round], "forced").unwrap();
        let sites = get_field(round, "fold_sites").and_then(Value::as_array).unwrap();
        sites
            .iter()
            .map(|s| {
                let path = get_str(s, "path").unwrap();
                let file = path.rsplit('/').next().unwrap().to_owned();
                (get_str(s, "class").unwrap().to_owned(), file, get_u64(s, "offset").unwrap())
            })
            .collect()
    };
    let call = ADL_HOLD.find("adl_begin(*").unwrap() as u64;
    let expected = vec![("adl_hold:ordinary_lookup".to_owned(), "h.h".to_owned(), call)];
    let census = |summary: &Value| get_field(summary, "stayer_census").cloned().unwrap();

    let (off, patch) = run("off", &[]);
    assert!(get_field(&off, "forced").is_none(), "{off:?}");
    assert_eq!(get_str(&off, "stop_reason"), Some("refusal_free"), "{off:?}");
    assert!(patch.is_empty(), "{patch}");
    assert_eq!(get_u64(&census(&off), "movers"), Some(0), "{off:?}");

    let (step1, patch) = run("step1", STEP1);
    assert_eq!(get_str(&step1, "stop_reason"), Some("forced_unverified"), "{step1:?}");
    assert_eq!(fold(&step1, 0), expected, "{:?}", forced(&step1));
    let total = get_field(forced(&step1), "fold").unwrap();
    assert_eq!(get_u64(total, "adl_hold:ordinary_lookup"), Some(1), "{total:?}");
    assert!(patch.contains("acme::adl_begin(x)"), "{patch}");
    assert!(patch.contains("namespace legacy { namespace detail { template"), "{patch}");

    let (step2, _) = run("step2", STEP2);
    assert_eq!(fold(&step2, 0), expected, "{:?}", forced(&step2));
    assert_ne!(get_str(&step2, "stop_reason"), Some("fold_error"), "{step2:?}");
    assert_eq!(get_u64(&census(&step2), "movers"), Some(0), "{step2:?}");
}
