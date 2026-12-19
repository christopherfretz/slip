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

/// WP-277: every forced site of every round kept has an outcome: the census
/// reads the set whose image the round's verdicts and repairs read.
fn assert_every_site_has_an_outcome(summary: &Value) {
    let rounds = get_field(summary, "rounds").and_then(Value::as_array).unwrap();
    for round in rounds {
        let Some(sites) = get_field(round, "forced")
            .and_then(|f| get_field(f, "sites"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for site in sites {
            let outcome = get_field(site, "outcome");
            assert!(outcome.is_some_and(|o| o.as_str().is_some()), "{site:?} in {round:?}");
        }
    }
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
    assert_every_site_has_an_outcome(&summary);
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
/// refutes `a.cpp`'s reader as a unit, the pairs go to their own refusal
/// (step 2 of the undo ladder) and it ends as main does, with both units
/// staying.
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
    // The undo ladder: a pair goes to step 2, its own refusal with its own
    // pins, so the two units are pinned as main pins them, not as
    // `verify_rejected`.
    assert_eq!(pinned(&step2, "directive_visibility_unknown"), Some(2), "{step2:?}");
    assert_eq!(pinned(&step2, "verify_rejected"), None, "{step2:?}");
}

/// One `migrate run` over `files` in a fresh root (every file owned, `a.cpp`
/// the one command), with `policy` and `env`: its summary and patch.
fn run_tu(
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
    env: &[(&str, &str)],
) -> (Value, String) {
    run_tu_in(&test_root(tag), files, policy, env)
}

/// [`run_tu`] in `root`, which the caller keeps (its store with it).
fn run_tu_in(
    root: &Path,
    files: &[(&str, &str)],
    policy: &str,
    env: &[(&str, &str)],
) -> (Value, String) {
    run_units_in(root, files, &["a.cpp"], policy, env)
}

/// [`run_tu_in`] with `units` the commands, in that order.
fn run_units_in(
    root: &Path,
    files: &[(&str, &str)],
    units: &[&str],
    policy: &str,
    env: &[(&str, &str)],
) -> (Value, String) {
    let tag = root.to_string_lossy();
    for (name, text) in files {
        fs::write(root.join(name), text).unwrap();
    }
    let policy_path = root.join("policy");
    fs::write(&policy_path, policy).unwrap();
    let cdb = write_cdb(root, oracle::oracle().as_command_word(), units);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    args.extend(os(&["--closed-world", "--placement-assumptions"]));
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", root.to_path_buf()),
        ("--policy", policy_path),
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
}

/// The ordinary-lookup hold of the WP-277 blocker, reduced: the staying alias
/// `IterOfRange`'s dependent call `adl_begin(...)` finds the moving
/// `adl_begin` by ordinary lookup at definition time (a kind-35 row), and
/// `other` moves with no tie to either.
const ADL_HOLD: &str = "#pragma once\nnamespace legacy {\n\
                        template <class T> T *adl_begin(T &t) { return &t; }\n\
                        inline int other() { return 3; }\n\
                        namespace detail {\ntemplate <class R> using IterOfRange = \
                        decltype(adl_begin(*static_cast<R *>(nullptr)));\n}\n}\n";

/// Switch off, the row ties `adl_begin` to its stayer (`S6:ordinary_lookup`)
/// and only `other` moves. Step 1 lets the split row through as a fold
/// proposal (`adl_hold:ordinary_lookup` at the call) and writes it:
/// `adl_begin` moves. Step 2: verify refutes the reader, and the refutation is
/// the site's: the gate pins the end of the row its stayer left behind
/// (`adl_begin`), by the site's cause, and freezes no reader (no S8, nothing
/// unattributed), so `other` still moves.
#[test]
fn wp277_forces_an_ordinary_lookup_hold_split_by_a_stayer() {
    let source = "#include \"h.h\"\nint use() { int x = 1; \
                  legacy::detail::IterOfRange<int> p = legacy::adl_begin(x); \
                  return *p + legacy::other(); }\n";
    let files = [("h.h", ADL_HOLD), ("a.cpp", source)];
    let policy = "stay legacy::detail::IterOfRange\n";
    let run = |tag: &str, env| run_tu(&format!("wp277-adl-hold-{tag}"), &files, policy, env);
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
    let rules = |summary: &Value| -> Vec<String> {
        let census = census(summary);
        let Some(Value::Object(rules)) = get_field(&census, "by_rule") else { return vec![] };
        rules.iter().map(|(rule, _)| rule.clone()).collect()
    };

    let (off, patch) = run("off", &[]);
    assert!(get_field(&off, "forced").is_none(), "{off:?}");
    assert_eq!(get_str(&off, "stop_reason"), Some("refusal_free"), "{off:?}");
    assert!(rules(&off).contains(&"S6:ordinary_lookup".to_owned()), "{off:?}");
    assert_eq!(get_u64(&census(&off), "movers"), Some(1), "{off:?}");
    assert!(patch.contains("acme::other()") && !patch.contains("acme::adl_begin"), "{patch}");

    let (step1, patch) = run("step1", STEP1);
    assert_eq!(get_str(&step1, "stop_reason"), Some("forced_unverified"), "{step1:?}");
    assert_eq!(fold(&step1, 0), expected, "{:?}", forced(&step1));
    let total = get_field(forced(&step1), "fold").unwrap();
    assert_eq!(get_u64(total, "adl_hold:ordinary_lookup"), Some(1), "{total:?}");
    assert!(patch.contains("acme::adl_begin(x)"), "{patch}");
    assert!(patch.contains("namespace legacy { namespace detail { template"), "{patch}");

    let (step2, patch) = run("step2", STEP2);
    assert_eq!(fold(&step2, 0), expected, "{:?}", forced(&step2));
    assert_eq!(get_str(&step2, "stop_reason"), Some("refusal_free"), "{step2:?}");
    assert_eq!(pinned(&step2, "forced:adl_hold:ordinary_lookup"), Some(1), "{step2:?}");
    let refuted = get_field(forced(&step2), "refutation_pins").unwrap();
    assert_eq!(get_u64(refuted, "forced:adl_hold:ordinary_lookup"), Some(1), "{refuted:?}");
    let unattributed = get_field(forced(&step2), "unattributed").and_then(Value::as_array);
    assert_eq!(unattributed.map(<[Value]>::len), Some(0), "{step2:?}");
    assert!(rules(&step2).iter().all(|rule| !rule.starts_with("S8")), "{step2:?}");
    assert_eq!(get_u64(&census(&step2), "movers"), Some(1), "{step2:?}");
    assert!(patch.contains("acme::other()") && !patch.contains("acme::adl_begin"), "{patch}");
}

/// Defect 2 (a): the ADL shape with a second split hold in the same header,
/// `EndOf`'s `adl_end(...)`, which the moved `Tag` keeps reachable by ADL so
/// the post-image parses. Step 2's first gate rejects `a.cpp`'s reader with
/// one error, at `adl_begin(*`: that position blames the first fold check
/// alone. The second check is in a file the reader read but nothing blames
/// it: it is cleared as collateral and that gate does not pin its repair
/// (the file fallback would pin both). The next gate reads `EndOf` as
/// changed (ordinary lookup became ADL): that finding blames the second
/// check, by kind and key. The gate records its overlay and the reader's
/// error position, message and findings; the shard path it names dumps.
#[test]
fn wp277_blames_the_site_under_the_error_and_clears_the_other() {
    let header = "#pragma once\nnamespace legacy {\n\
                  template <class T> T *adl_begin(T &t) { return &t; }\n\
                  inline int other() { return 3; }\n\
                  struct Tag { int v = 4; };\n\
                  inline Tag *adl_end(Tag &t) { return &t; }\n\
                  namespace detail {\n\
                  template <class R> using IterOfRange = \
                  decltype(adl_begin(*static_cast<R *>(nullptr)));\n\
                  template <class R> using EndOf = \
                  decltype(adl_end(*static_cast<R *>(nullptr)));\n}\n}\n";
    let source = "#include \"h.h\"\nint use() { int x = 1; \
                  legacy::detail::IterOfRange<int> p = legacy::adl_begin(x); legacy::Tag t; \
                  legacy::detail::EndOf<legacy::Tag> q = &t; \
                  return *p + legacy::other() + q->v; }\n";
    let files = [("h.h", header), ("a.cpp", source)];
    let policy = "stay legacy::detail::IterOfRange\nstay legacy::detail::EndOf\n";
    let root = test_root("wp277-blame-two-holds");
    let (step2, _) = run_tu_in(&root, &files, policy, STEP2);
    assert_eq!(get_str(&step2, "stop_reason"), Some("refusal_free"), "{step2:?}");
    assert_every_site_has_an_outcome(&step2);
    let rounds = rounds_of(&step2);
    let round = get_field(&rounds[0], "forced").unwrap();
    let begin = header.find("adl_begin(*").unwrap() as u64;
    let end = header.find("adl_end(*").unwrap() as u64;
    let checks: Vec<(u64, String, Option<String>)> = get_field(round, "fold_sites")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(|c| {
            let by = get_field(c, "blamed_by").and_then(|b| get_str(b, "by")).map(str::to_owned);
            (get_u64(c, "offset").unwrap(), get_str(c, "outcome").unwrap().to_owned(), by)
        })
        .collect();
    let expected = vec![
        (begin, "refuted".to_owned(), Some("error_position".to_owned())),
        (end, "collateral_cleared".to_owned(), None),
    ];
    assert_eq!(checks, expected, "{round:?}");
    let pins = get_field(round, "refutation_pins").unwrap();
    assert_eq!(get_u64(pins, "forced:adl_hold:ordinary_lookup"), Some(1), "{round:?}");
    let outcomes = get_field(round, "site_outcomes").unwrap();
    assert_eq!(get_u64(outcomes, "fold_refuted"), Some(1), "{outcomes:?}");
    assert_eq!(get_u64(outcomes, "fold_collateral_cleared"), Some(1), "{outcomes:?}");

    // The first gate's audit record: its overlay, and the reader's error at
    // `adl_begin(*` in the post-image (line 8 of the rewritten header).
    let gate = get_field(&rounds[0], "publication").unwrap();
    assert_eq!(get_str(gate, "overlay").map(str::len), Some(64), "{gate:?}");
    let reader = &get_field(gate, "rejected").and_then(Value::as_array).unwrap()[0];
    assert!(get_str(reader, "message").unwrap().contains("adl_begin"), "{reader:?}");
    let points = get_field(reader, "error_points").and_then(Value::as_array).unwrap();
    assert_eq!(points.len(), 1, "{reader:?}");
    assert!(get_str(&points[0], "path").unwrap().ends_with("h.h"), "{reader:?}");
    assert_eq!(get_u64(&points[0], "line"), Some(8), "{reader:?}");
    // Error 0 also carries Kiln's id and caret as fields: the caret is the
    // place the gate computed from the image.
    let first = get_field(reader, "first_error").unwrap();
    assert!(get_str(first, "diag_id").is_some_and(|id| !id.is_empty()), "{first:?}");
    let caret = get_field(first, "caret").unwrap();
    assert!(get_str(caret, "file").unwrap().ends_with("h.h"), "{first:?}");
    assert_eq!(get_u64(caret, "line"), Some(8), "{first:?}");
    assert_eq!(get_u64(caret, "col"), get_u64(&points[0], "column"), "{first:?}");

    // The next gate: `EndOf` changed, which blames the second check by its
    // finding; the shard the record names holds that finding.
    let gate = get_field(&rounds[1], "publication").unwrap();
    let reader = &get_field(gate, "rejected").and_then(Value::as_array).unwrap()[0];
    let shard = root.join("store").join(get_str(reader, "shard").unwrap());
    let shard = slip_model::Shard::from_bytes(&fs::read(&shard).unwrap()).unwrap();
    let dump = shard.audit_json();
    let findings = get_field(&dump, "findings").and_then(Value::as_array).unwrap();
    let alias = findings.iter().find(|f| get_str(f, "name") == Some("legacy::detail::EndOf"));
    let key = alias.and_then(|f| get_str(f, "key")).unwrap_or_else(|| panic!("{dump:?}"));
    let recorded = get_field(reader, "findings").and_then(Value::as_array).unwrap();
    assert!(recorded.iter().any(|f| get_str(f, "key") == Some(key)), "{reader:?}");
    let pins = get_field(get_field(&rounds[1], "forced").unwrap(), "refutation_pins").unwrap();
    assert_eq!(get_u64(pins, "forced:adl_hold:ordinary_lookup"), Some(1), "{pins:?}");
    assert_eq!(pinned(&step2, "forced:adl_hold:ordinary_lookup"), Some(2), "{step2:?}");
}

/// RQ-24 under forcing: the staying `g` calls `f` through `using a::f;`, which
/// a macro writes (FU-1 `c1` with the declaration in `USE_F`). The
/// declarator's claim refuses `macro_body`, so `f` is declined
/// (`shadow_declined`), and the set then forces the declarator's site. The
/// summary counts the declined name, and counts it again as one whose
/// using-declaration's refusal was forced, in round 1 and at the top.
#[test]
fn wp277_counts_shadow_declined_names_on_a_forced_using() {
    let source = "namespace a { inline int f(int) { return 2; } }\n\
                  namespace legacy { namespace a { inline int f(int) { return 1; } } }\n\
                  #define USE_F using a::f;\n\
                  namespace legacy { USE_F inline int g() { return f(1); } }\n\
                  int main() { return legacy::g(); }\n";
    let files = [("a.cpp", source)];
    let policy = "stay legacy::g\n";
    let (off, _) = run_tu("wp277-shadow-off", &files, policy, &[]);
    assert!(get_field(&off, "forced").is_none(), "{off:?}");

    let (on, _) = run_tu("wp277-shadow-on", &files, policy, STEP2);
    assert_every_site_has_an_outcome(&on);
    let round = get_field(&rounds_of(&on)[0], "forced").unwrap();
    let using = source.find("a::f;").unwrap() as u64;
    let sites = forced_sites_of(&on, "macro_body");
    assert!(sites.iter().any(|(_, lo, _)| *lo == using), "{sites:?}");
    for counts in [round, forced(&on)] {
        assert_eq!(get_u64(counts, "shadow_declined_names"), Some(1), "{counts:?}");
        assert_eq!(get_u64(counts, "shadow_declined_on_forced_using"), Some(1), "{counts:?}");
    }
}

/// The forced sites of every class in any round, `(path, lo, hi)`.
fn all_forced_sites(summary: &Value) -> Vec<(String, u64, u64)> {
    let rounds = get_field(summary, "rounds").and_then(Value::as_array).unwrap();
    let mut out: Vec<(String, u64, u64)> = rounds
        .iter()
        .filter_map(|round| get_field(get_field(round, "forced")?, "sites")?.as_array())
        .flatten()
        .map(|site| {
            let path = get_str(site, "path").unwrap().to_owned();
            (path, get_u64(site, "lo").unwrap(), get_u64(site, "hi").unwrap())
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// WP-277, the undo ladder's invariant: a forced run in which every forced
/// site is at step 2 (its own refusal, with its own pins) plans as the run
/// without forcing. Every site of a forced run listed as refuted, the final
/// patch and the stayers pinned by class are those of the unforced run.
#[test]
fn wp277_every_site_at_step_2_plans_as_unforced() {
    let additional = [("memory.h", wp259::MIXED)];
    let run = |name: &str, env: &[(&str, &str)]| {
        let root = test_root(name);
        let summary = run_with_env(&root, "0", wp259::SOURCE, wp259::POLICY, &additional, &[], env);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        let patch = patch.replace(root.to_string_lossy().as_ref(), "<root>");
        (root, summary, patch)
    };
    let (_, off, off_patch) = run("wp277-step2-off", &[]);
    let (root, on, _) = run("wp277-step2-forced", STEP2);
    let sites = all_forced_sites(&on);
    assert!(!sites.is_empty(), "{:?}", forced(&on));

    let again = test_root("wp277-step2-all");
    let (from, to) = (root.to_string_lossy(), again.to_string_lossy());
    let mut rows = String::new();
    for (path, lo, hi) in &sites {
        rows.push_str(&path.replacen(from.as_ref(), &to, 1));
        for field in [lo.to_string(), hi.to_string()] {
            rows.push('\t');
            rows.push_str(&field);
        }
        rows.push('\n');
    }
    let refuted = root.join("refuted.tsv");
    fs::write(&refuted, rows).unwrap();
    let tsv = refuted.to_string_lossy().into_owned();
    let env = [STEP2[0], ("SLIP_FORCE_REFUTED", tsv.as_str())];
    let summary = run_with_env(&again, "0", wp259::SOURCE, wp259::POLICY, &additional, &[], &env);
    let patch = fs::read_to_string(again.join("final.patch")).unwrap();
    assert_eq!(patch.replace(to.as_ref(), "<root>"), off_patch);
    assert!(all_forced_sites(&summary).is_empty(), "{:?}", forced(&summary));
    let census = |s: &Value| {
        get_field(s, "stayer_census").and_then(|c| get_field(c, "pinned_by_class")).cloned()
    };
    assert_eq!(census(&summary), census(&off), "{summary:?}");
}

/// One `migrate run` over `files` under `root/src` (`src/dep` read-only,
/// `a.cpp` the one command; the patch relative to `src`), with `env`: its
/// summary and patch.
fn run_src(root: &Path, files: &[(String, String)], env: &[(&str, &str)]) -> (Value, String) {
    let tag = root.to_string_lossy();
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
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    (summary, patch)
}

/// A header of 24 directive pairs (the DVU pair shape), enough errors to
/// pass the default error limit once forced.
fn error_limit_files() -> Vec<(String, String)> {
    use std::fmt::Write as _;
    const PAIRS: usize = 24;
    let mut header = "#pragma once\n#include \"h.h\"\n".to_owned();
    for i in 0..PAIRS {
        let _ = write!(
            header,
            "namespace n{i} {{\nusing namespace legacy;\n\
             inline bool f(APInt a) {{ return 1ul == a; }}\n}}\n"
        );
    }
    [
        (
            "h.h",
            "#pragma once\nnamespace legacy { struct APInt { int v; };\n\
             inline bool operator==(unsigned long, const APInt&) { return true; } }\n",
        ),
        ("t.h", header.as_str()),
        ("dep/late.h", "#pragma once\nnamespace legacy { inline int stays() { return 2; } }\n"),
        (
            "a.cpp",
            "#include \"t.h\"\n#include \"dep/late.h\"\nusing namespace legacy;\n\
             int user() { return n0::f(APInt{1}) + stays(); }\n",
        ),
    ]
    .iter()
    .map(|(p, t)| ((*p).to_owned(), (*t).to_owned()))
    .collect()
}

/// WP-277, the undo ladder's invariant past Kiln's error limit: the DVU pair
/// shape (`wp277_forces_a_dvu_pair_until_verify_refutes_it`) with 24
/// directive pairs in one header. Forced, every pair's old leg names a
/// namespace the image no longer has there, so the unit's post-image parse
/// has more errors than the default limit (19) and Kiln cuts it before
/// `dep/late.h` (`cut_by_error_limit`, and the file counts as unread,
/// `cut_unread_files`). Every forced site listed as refuted (step 2), the run
/// plans as the unforced one: the same patch and the same stayers pinned by
/// class. Directive pairs read the ladder's rung; fold checks do not, so none
/// is forced here.
#[test]
fn wp277_every_site_at_step_2_plans_as_unforced_past_the_error_limit() {
    use std::fmt::Write as _;
    let files = error_limit_files();
    let (off, off_patch) = run_src(&test_root("wp277-limit-off"), &files, &[]);
    assert!(get_field(&off, "forced").is_none(), "{off:?}");

    let root = test_root("wp277-limit-forced");
    let (on, _) = run_src(&root, &files, STEP2);
    let sites = all_forced_sites(&on);
    assert!(sites.len() > 19, "{:?}", forced(&on));
    let total = |name: &str| get_u64(forced(&on), name);
    let parses = get_field(forced(&on), "post_image_parses").unwrap();
    assert!(get_u64(parses, "cut_by_error_limit").unwrap() >= 1, "{:?}", forced(&on));
    assert!(total("cut_unread_files").unwrap() >= 1, "{:?}", forced(&on));
    assert!(total("cut_units_with_unread_files").unwrap() >= 1, "{:?}", forced(&on));

    let again = test_root("wp277-limit-all");
    let (from, to) = (root.to_string_lossy(), again.to_string_lossy());
    let mut rows = String::new();
    for (path, lo, hi) in &sites {
        let _ = writeln!(rows, "{}\t{lo}\t{hi}", path.replacen(from.as_ref(), &to, 1));
    }
    let refuted = root.join("refuted.tsv");
    fs::write(&refuted, rows).unwrap();
    let tsv = refuted.to_string_lossy().into_owned();
    let env = [STEP2[0], ("SLIP_FORCE_REFUTED", tsv.as_str())];
    let (summary, patch) = run_src(&again, &files, &env);
    assert_eq!(patch, off_patch);
    assert!(all_forced_sites(&summary).is_empty(), "{:?}", forced(&summary));
    let census = |s: &Value| {
        get_field(s, "stayer_census").and_then(|c| get_field(c, "pinned_by_class")).cloned()
    };
    assert_eq!(census(&summary), census(&off), "{summary:?}");
}

/// WP-277, the round-1 freeze in miniature (`YAMLTraits.h`'s
/// `LLVM_YAML_IS_SEQUENCE_VECTOR`): a header macro whose body opens
/// `namespace legacy { namespace yaml {` and specializes a template the run
/// moves. The macro body's site has no candidate (`macro_body`, kept as
/// written), and every reader's error 0 is spelled in the `#define` body
/// (its caret the expansion). Three readers share that error 0.
const SEQ_HEADER: &str = "#pragma once\n\
                          namespace legacy { namespace yaml {\n\
                          template <class T> struct SeqTraits { static const bool flow = true; };\n\
                          } }\n\
                          #define DECLARE_SEQ(Type) namespace legacy { namespace yaml { \\\n\
                          template <> struct SeqTraits<Type> { static const bool flow = false; }; } }\n\
                          struct Foo {};\n\
                          DECLARE_SEQ(Foo)\n";

/// The three readers of [`SEQ_HEADER`] each, as the hub's round 1 at
/// error limit 0 (lib-support slice).
fn seq_files() -> [(&'static str, &'static str); 4] {
    [
        ("y.h", SEQ_HEADER),
        ("a.cpp", "#include \"y.h\"\nint a() { return legacy::yaml::SeqTraits<Foo>::flow; }\n"),
        ("b.cpp", "#include \"y.h\"\nint b() { return legacy::yaml::SeqTraits<int>::flow; }\n"),
        ("c.cpp", "#include \"y.h\"\nint c() { return legacy::yaml::SeqTraits<char>::flow; }\n"),
    ]
}

/// WP-277 (a), (b), (c): round 1 of the hub's lib-support slice in
/// miniature. Three readers include a header whose macro opens the legacy
/// namespace in its `#define` body (a `macro_body` site with no candidate,
/// kept as written by force); forced, every reader's error 0 is spelled in
/// that body. Each reader takes the refutation at the kept site, which
/// steps to its own refusal once: no reader is frozen in any round
/// (`first_error_outside_forced_sites` was the round-1 freeze), and each
/// round's plan keeps no more than the unforced plan at the same pins.
/// Round 2's set is refused by the stepped site's own (unforced) refusal
/// only (`refusals_by_rung`).
#[test]
fn wp277_readers_sharing_error_0_at_a_kept_macro_body_site_are_not_frozen() {
    let root = test_root("wp277-seq");
    let units = ["a.cpp", "b.cpp", "c.cpp"];
    let (summary, _) = run_units_in(&root, &seq_files(), &units, "", STEP2);
    let f = forced(&summary);
    let rounds = get_field(f, "rounds").and_then(Value::as_array).unwrap();
    let first = &rounds[0];
    assert_eq!(get_u64(first, "readers_blamed_from_first_error"), Some(3), "{f:?}");
    let ladder = get_field(first, "ladder").unwrap();
    assert_eq!(get_u64(ladder, "step2"), Some(1), "{f:?}");
    assert_eq!(get_u64(ladder, "step3"), Some(0), "{f:?}");
    let outcomes = get_field(first, "site_outcomes").unwrap();
    assert_eq!(get_u64(outcomes, "refuted"), Some(1), "{f:?}");
    // (d): round 2's set is refused by the stepped site's own refusal only.
    let Some(Value::Object(refusals)) =
        rounds.get(1).and_then(|r| get_field(r, "refusals_by_rung"))
    else {
        panic!("{f:?}")
    };
    assert!(!refusals.is_empty(), "{f:?}");
    assert!(refusals.iter().all(|(rung, _)| rung.starts_with("at_step_2:")), "{f:?}");
    for (i, round) in rounds.iter().enumerate() {
        let frozen = get_field(round, "frozen_readers").and_then(Value::as_array).unwrap();
        assert!(frozen.is_empty(), "round {}: {f:?}", i + 1);
        assert_eq!(get_u64(round, "frozen_with_forced_left"), Some(0), "{f:?}");
        let unforced = get_field(round, "unforced_plan").unwrap();
        for count in ["stayers", "s8_units"] {
            assert!(
                get_u64(round, count).unwrap() <= get_u64(unforced, count).unwrap(),
                "round {} {count}: {f:?}",
                i + 1
            );
        }
    }
    let all = get_field(&summary, "rounds").and_then(Value::as_array).unwrap();
    assert!(all.iter().all(|r| get_u64(r, "frozen_total") == Some(0)), "{summary:?}");
    let rejected = all[0]
        .get("publication")
        .and_then(|g| g.get("rejected"))
        .and_then(Value::as_array)
        .unwrap();
    assert_eq!(rejected.len(), 3, "{summary:?}");
    for reader in rejected {
        assert_eq!(get_str(reader, "blamed_from"), Some("first_error"), "{reader:?}");
        assert!(get_field(reader, "frozen").is_none_or(|v| *v == Value::Null), "{reader:?}");
    }
}

/// WP-277: `SLIP_FORCE_ERROR_LIMIT=0` runs a forced run's post-image
/// parses with no error limit: none is cut by it (unset, the same run's
/// parses are cut, as `wp277_every_site_at_step_2_plans_as_unforced_past_
/// the_error_limit` shows). Without the switch it changes nothing.
#[test]
fn wp277_the_error_limit_switch_lifts_the_limit() {
    let files = error_limit_files();
    let env = [STEP2[0], ("SLIP_FORCE_ERROR_LIMIT", "0")];
    let (on, _) = run_src(&test_root("wp277-limit-zero"), &files, &env);
    let parses = get_field(forced(&on), "post_image_parses").unwrap();
    assert_eq!(get_u64(parses, "cut_by_error_limit"), Some(0), "{:?}", forced(&on));
    assert!(get_u64(parses, "complete_with_errors").unwrap() >= 1, "{:?}", forced(&on));
    let (off, _) =
        run_src(&test_root("wp277-limit-zero-off"), &files, &[("SLIP_FORCE_ERROR_LIMIT", "0")]);
    assert!(get_field(&off, "forced").is_none(), "{off:?}");
}
