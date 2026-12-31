//! `spec/migrate.md` §9.2, placement assumptions: Kiln's observed-unit scope
//! (A8, Kiln WP-5412) closed over the compile database by the agreement rule.
//! A cut that fleet scope refuses in some command is admitted when every
//! command in which Kiln reports the position live admits it on A8 with the
//! same scope witness (C2 to C4), and a wrap only when every command has all
//! of its cuts live or none (C5). The waived step-7 findings of the admitted
//! answers are the run's records (`placement-hazards.N`, `assumptions.a8`).
use std::path::Path;

use super::{
    ORDINARY, Value, case_scratch, fs, get_field, get_str, json, one_pass, oracle, os,
    run_progress, run_slip_env, test_root,
};

/// The scope-changing arm of the A6 fixtures (`wp217_placement.rs`): it opens
/// and closes a namespace through one macro name, so a command that takes it
/// reads the namespace `legacy` at the same tokens, but fleet scope refuses
/// every cut after it in that command.
const SCOPE_ARM: &str = "#ifdef A6_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n\
                         #define WRAP }\nWRAP\n#endif\n";

/// The one pass with the images judged by the commands' compiler: the outcome digest
/// decides nothing while a unit stays in an unnamed namespace.
const COMPILED: &[&str] = &["--judged-control"];

const LEGACY: &str = "namespace legacy {\ninline int move() { return 1; }\n\
                      inline int stay() { return 2; }\ninline int other() { return 3; }\n}\n";

const USES: &str = "{ return legacy::move() + legacy::stay() + legacy::other(); }\n";

struct Run {
    report: Value,
    patch: String,
    store: std::path::PathBuf,
    /// Keeps the run's directory for the checks of its store.
    _root: case_scratch::Scratch,
}

/// One closed-world run with `--placement-assumptions` over `units`, each
/// `(name, source, flag)` compiled as `name.cpp` with `-std=c++17 flag`.
fn run(label: &str, header: &str, units: &[(&str, String, &str)], stays: &str) -> Run {
    run_by(COMPILED, label, header, units, stays)
}

/// [`run`] with the options `pass`.
fn run_by(
    pass: &[&str],
    label: &str,
    header: &str,
    units: &[(&str, String, &str)],
    stays: &str,
) -> Run {
    let root = test_root(&format!("wp256-{label}"));
    let (report, patch, store) = run_in(pass, label, &root, header, units, stays);
    Run { report, patch, store, _root: root }
}

/// [`run_by`] inside an existing directory `root`.
fn run_in(
    pass: &[&str],
    label: &str,
    root: &Path,
    header: &str,
    units: &[(&str, String, &str)],
    stays: &str,
) -> (Value, String, std::path::PathBuf) {
    fs::write(root.join("h.h"), header).unwrap();
    let mut commands = Vec::new();
    for (name, source, flag) in units {
        let file = root.join(format!("{name}.cpp"));
        fs::write(&file, source).unwrap();
        commands.push((file, *flag));
    }
    let policy = root.join("policy");
    fs::write(&policy, stays).unwrap();
    let db = root.join("compile_commands.json");
    let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let rows = commands.iter().map(|(file, flag)| {
        let file = file.to_string_lossy().into_owned();
        let arguments = [compiler.as_str(), "-std=c++17", "-c", flag, file.as_str()]
            .into_iter()
            .filter(|arg| !arg.is_empty())
            .map(|arg| Value::Str(arg.to_owned()))
            .collect();
        Value::Object(vec![
            ("directory".into(), Value::Str(root.to_string_lossy().into_owned())),
            ("file".into(), Value::Str(file)),
            ("arguments".into(), Value::Array(arguments)),
        ])
    });
    fs::write(&db, json::write_pretty(&Value::Array(rows.collect())).unwrap()).unwrap();
    let store = root.join("store");
    let summary = root.join("summary.json");
    let patch = root.join("change.patch");
    let vfs = root.join("vfs.json");
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--closed-world",
        "--placement-assumptions",
    ]);
    for (flag, path) in [
        ("--db", db.as_path()),
        ("--owned", root),
        ("--policy", policy.as_path()),
        ("--store", store.as_path()),
        ("--summary", summary.as_path()),
        ("--patch", patch.as_path()),
        ("--vfs", vfs.as_path()),
    ] {
        args.extend([flag.into(), path.as_os_str().to_owned()]);
    }
    args.extend(one_pass(pass));
    let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(status, 0, "{label}: {stdout}\n{stderr}");
    fs::write(root.join("stderr"), &stderr).unwrap();
    let report = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let patch = fs::read_to_string(&patch).unwrap_or_default();
    // Whatever moved, every configuration of the database still compiles.
    for (file, flag) in &commands {
        let mut cmd = oracle::oracle().compile();
        cmd.args(["-std=c++17", "-fsyntax-only"]);
        if !flag.is_empty() {
            cmd.arg(flag);
        }
        if vfs.is_file() {
            cmd.arg("-ivfsoverlay").arg(&vfs);
        }
        let out = cmd.arg(file).output().unwrap();
        assert!(
            out.status.success(),
            "{label}: {}: {}",
            file.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    (report, patch, store)
}

fn a8(report: &Value) -> &Value {
    get_field(get_field(report, "assumptions").unwrap(), "a8").unwrap()
}

fn array<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    get_field(v, key).and_then(Value::as_array).unwrap_or_default()
}

fn used_a8(report: &Value) -> bool {
    array(report, "rounds").iter().any(|round| {
        get_field(round, "placement_assumptions")
            .is_some_and(|used| get_field(used, "A8-observed-unit").is_some())
    })
}

fn moved(patch: &str) -> bool {
    patch.contains("+namespace acme {") && patch.contains("acme::move()")
}

/// The findings (`records`) and the commands' instance lines in them of
/// every planning round's records file, with the run's directory as `<root>`.
struct Hazards {
    records: String,
    instances: String,
}

fn hazard_records(store: &Path) -> Hazards {
    let root = store.parent().unwrap().to_string_lossy().into_owned();
    let mut out = Hazards { records: String::new(), instances: String::new() };
    for entry in fs::read_dir(store).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.starts_with("placement-hazards.") && path.is_file() {
            let text = fs::read_to_string(&path).unwrap().replace(&root, "<root>");
            let (records, instances) = text.split_once("# instances\n").unwrap_or((&text, ""));
            out.records.push_str(records);
            out.instances.push_str(instances);
        }
    }
    out
}

/// The dead-arm database ([`a8_admits_a_cut_whose_only_refusing_command_has_it_dead`]).
fn dead_units(extra: bool) -> (String, Vec<(&'static str, String, &'static str)>) {
    let header = format!("{SCOPE_ARM}#ifndef A6_SCOPE\n{LEGACY}#endif\n");
    let mut units = vec![
        ("first", format!("#include \"h.h\"\nint first() {USES}"), "-UA6_SCOPE"),
        ("second", "#include \"h.h\"\nint second() { return 0; }\n".to_owned(), "-DA6_SCOPE"),
    ];
    if extra {
        units.push(("third", format!("#include \"h.h\"\nint third() {USES}"), "-UA6_SCOPE"));
    }
    (header, units)
}

fn stays() -> &'static str {
    "stay legacy::stay()\n"
}

/// The main gain. `second.cpp` takes the scope-changing arm, so fleet scope
/// cannot close the A6 waiver `first.cpp` relies on: the arm is live in a
/// command that does not certify the cut. That command reads the header but
/// never the namespace (it is in the arm's twin), so Kiln reports every cut
/// of the wrap dead there, and A8 admits the wrap on `first.cpp`'s answer
/// alone. Before A8 the waiver was refused and nothing moved.
#[test]
fn a8_admits_a_cut_whose_only_refusing_command_has_it_dead() {
    let (header, units) = dead_units(false);
    let out = run("dead", &header, &units, stays());
    let a8 = a8(&out.report);
    assert_eq!(get_field(a8, "enabled"), Some(&Value::Bool(true)), "{a8:?}");
    // Every round record under A8 still carries the H-F and wrap-cause
    // counts the runs are compared on.
    let rounds = array(&out.report, "rounds");
    assert!(!rounds.is_empty());
    for round in rounds {
        for key in ["hf_roots", "hf_uncovered_stayers", "wrap_causes"] {
            assert!(get_field(round, key).is_some(), "{key}: {round:?}");
        }
    }
    assert!(moved(&out.patch), "{}\n{}", out.patch, json::write_pretty(&out.report).unwrap());
    assert!(used_a8(&out.report), "{:?}", get_field(&out.report, "rounds"));
    assert!(array(a8, "refused").is_empty(), "{a8:?}");
    // The step-7 findings the A8 answers carry are the run's records: the
    // scope-changing arm the second command takes is one of them.
    let Hazards { records, instances } = hazard_records(&out.store);
    assert!(records.contains("A6_SCOPE"), "{records}");
    assert!(records.lines().all(|line| line.contains("waived=")), "{records}");
    // Each record carries Kiln's observed part of the finding as Kiln states
    // it: the raising site's order to the cut, the obligation, and whether
    // fleet scope refuses on it; each command's instances in it follow.
    assert!(
        records.lines().all(|line| line.contains("observed={order=")
            && line.contains(" obligation=")
            && line.contains(" demoted=")),
        "{records}"
    );
    assert!(records.lines().any(|line| line.contains("demoted=true")), "{records}");
    assert!(
        !instances.is_empty()
            && instances.lines().all(|line| line.starts_with("command=")
                && line.contains(" raised=")
                && line.contains(" obligation=")),
        "{instances}"
    );
    assert!(
        array(a8, "hazards")
            .iter()
            .any(|row| get_str(row, "record").is_some_and(|record| record.contains("A6_SCOPE"))),
        "{a8:?}"
    );
    // `spec/landed/migrate/WP-1025.md` §4: standard error counts what was read.
    let stderr = fs::read_to_string(out.store.with_file_name("stderr")).unwrap();
    let waived = "slip: migrate run: waived findings: ";
    let lines: Vec<_> = stderr.lines().filter_map(|line| line.strip_prefix(waived)).collect();
    let [line] = lines[..] else { panic!("one line: {stderr}") };
    let read = line.strip_prefix("3 findings carry 6 cuts, 2 distinct; 2 keys held; ");
    let (bytes, rest) =
        read.and_then(|read| read.split_once(" bytes read in 1 files; ")).expect(line);
    assert!(bytes.parse::<u64>().unwrap() > 0 && rest.ends_with(" s"), "{line}");
}

/// `spec/landed/migrate/WP-1026.md` §4: with `-v` standard error has the count
/// of the check's answers, one line each time that cuts are closed.
#[test]
fn wp1026_a_run_says_how_many_answers_its_check_holds() {
    let (header, units) = dead_units(false);
    let pass = [COMPILED, &["-v"]].concat();
    let out = run_progress::aloud(|| run_by(&pass, "count", &header, &units, stays()));
    assert!(used_a8(&out.report), "{:?}", get_field(&out.report, "rounds"));
    let stderr = fs::read_to_string(out.store.with_file_name("stderr")).unwrap();
    let lines: Vec<_> = stderr.lines().filter(|line| line.contains("] check: ")).collect();
    assert!(!lines.is_empty(), "{stderr}");
    for line in lines {
        assert!(line.starts_with("slip: ["), "{line}");
        assert!(line.contains("] check: 2 cuts asked, 2 units, "), "{line}");
    }
}

/// The records grow with the findings, not with the commands that read
/// them: a third command that reads the header as `first.cpp` does adds no
/// record and no record bytes, only its count and its instance lines.
#[test]
fn a8_records_do_not_grow_with_the_reading_commands() {
    let count = |records: &str, key: &str| -> u64 {
        records
            .lines()
            .map(|line| {
                let at = line.find(key).unwrap() + key.len();
                line[at..].split(' ').next().unwrap().parse::<u64>().unwrap()
            })
            .sum()
    };
    let strip = |records: &str| -> Vec<String> {
        records.lines().map(|line| line.splitn(4, ' ').nth(3).unwrap().to_owned()).collect()
    };
    // Both runs share one scratch root with equal-length sibling directories
    // so embedded paths have the same byte length regardless of the global
    // scratch counter's digit width.
    let base = test_root("wp256-linear");
    let (two_root, three_root) = (base.join("run-2"), base.join("run-3"));
    assert_eq!(two_root.as_os_str().len(), three_root.as_os_str().len());
    fs::create_dir(&two_root).unwrap();
    fs::create_dir(&three_root).unwrap();
    let (header, units) = dead_units(false);
    let (two_report, _, two_store) =
        run_in(COMPILED, "linear-2", &two_root, &header, &units, stays());
    let (header, units) = dead_units(true);
    let (three_report, three_patch, three_store) =
        run_in(COMPILED, "linear-3", &three_root, &header, &units, stays());
    assert!(moved(&three_patch), "{three_patch}");
    let (two_records, three_records) = (hazard_records(&two_store), hazard_records(&three_store));
    assert!(!two_records.records.is_empty());
    assert_eq!(strip(&two_records.records), strip(&three_records.records));
    assert!(
        count(&three_records.records, "commands=") > count(&two_records.records, "commands="),
        "{}\n{}",
        two_records.records,
        three_records.records
    );
    assert!(
        three_records.instances.lines().count() > two_records.instances.lines().count(),
        "{}\n{}",
        two_records.instances,
        three_records.instances
    );
    for key in ["records", "record_bytes"] {
        assert_eq!(get_field(a8(&two_report), key), get_field(a8(&three_report), key), "{key}");
    }
}

/// Both commands read the namespace; `second.cpp` executes the scope-changing
/// arm, which fleet scope refuses even with A6. On A8 both commands admit the
/// cuts with the same witness (the one `namespace legacy {` of the header).
#[test]
fn a8_admits_a_cut_live_in_every_command_with_one_witness() {
    let header = format!("{SCOPE_ARM}{LEGACY}");
    let units = [
        ("first", format!("#include \"h.h\"\nint first() {USES}"), "-UA6_SCOPE"),
        ("second", format!("#include \"h.h\"\nint second() {USES}"), "-DA6_SCOPE"),
    ];
    let out = run("live", &header, &units, stays());
    let a8 = a8(&out.report);
    assert!(moved(&out.patch), "{}\n{}", out.patch, json::write_pretty(&out.report).unwrap());
    assert!(used_a8(&out.report));
    assert!(array(a8, "refused").is_empty(), "{a8:?}");
    assert_eq!(out.patch.matches("acme::move()").count(), 2, "{}", out.patch);
}

/// C2: a command that reads the header and does not compile gives no answer.
/// The database is then not a closed configuration set Slip can certify for,
/// so no A8 cut is admitted and nothing in the header moves. A judged run lists the
/// command and plans without it (WP-1028): the cuts are those of the others, and nothing
/// is published.
#[test]
fn a8_admits_nothing_when_a_reading_command_does_not_parse() {
    let header = format!("{SCOPE_ARM}{LEGACY}");
    let units = [
        ("first", format!("#include \"h.h\"\nint first() {USES}"), "-UA6_SCOPE"),
        ("second", format!("#include \"h.h\"\nint second() {USES}"), "-DA6_SCOPE"),
        ("broken", "#include \"h.h\"\nint broken( { return 0; }\n".to_owned(), ""),
    ];
    let out = run_unchecked(&["--site-ladders"], "c2", &header, &units);
    let refused = a8(&out.0);
    assert_eq!(get_field(refused, "enabled"), Some(&Value::Bool(false)), "{refused:?}");
    assert!(!moved(&out.1), "{}", out.1);
    assert!(!used_a8(&out.0));

    let (report, patch) = run_unchecked(COMPILED, "c2-listed", &header, &units);
    assert_eq!(get_str(&report, "stop_reason"), Some("conflicts"));
    assert_eq!(get_field(&report, "units_not_parsed"), Some(&Value::Int(1)));
    assert_eq!(get_field(a8(&report), "enabled"), Some(&Value::Bool(true)));
    assert_eq!(patch, "");
}

/// [`run`] for a database with a command that does not compile: no compile
/// check of the result, and the run may report the failure in its status.
fn run_unchecked(
    pass: &[&str],
    label: &str,
    header: &str,
    units: &[(&str, String, &str)],
) -> (Value, String) {
    let root = test_root(&format!("wp256-{label}"));
    fs::write(root.join("h.h"), header).unwrap();
    let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let mut rows = Vec::new();
    for (name, source, flag) in units {
        let file = root.join(format!("{name}.cpp"));
        fs::write(&file, source).unwrap();
        let file = file.to_string_lossy().into_owned();
        let arguments = [compiler.as_str(), "-std=c++17", "-c", flag, file.as_str()]
            .into_iter()
            .filter(|arg| !arg.is_empty())
            .map(|arg| Value::Str(arg.to_owned()))
            .collect();
        rows.push(Value::Object(vec![
            ("directory".into(), Value::Str(root.to_string_lossy().into_owned())),
            ("file".into(), Value::Str(file)),
            ("arguments".into(), Value::Array(arguments)),
        ]));
    }
    let db = root.join("compile_commands.json");
    fs::write(&db, json::write_pretty(&Value::Array(rows)).unwrap()).unwrap();
    let policy = root.join("policy");
    fs::write(&policy, stays()).unwrap();
    let summary = root.join("summary.json");
    let patch = root.join("change.patch");
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--closed-world",
        "--placement-assumptions",
    ]);
    let store = root.join("store");
    for (flag, path) in [
        ("--db", db.as_path()),
        ("--owned", root.as_ref()),
        ("--policy", policy.as_path()),
        ("--store", store.as_path()),
        ("--summary", summary.as_path()),
        ("--patch", patch.as_path()),
    ] {
        args.extend([flag.into(), path.as_os_str().to_owned()]);
    }
    args.extend(one_pass(pass));
    let (_, stdout, stderr) = run_slip_env(&args, Some("1"));
    let report = json::parse(&fs::read(&summary).unwrap_or_else(|e| {
        panic!("{label}: no summary ({e}): {stdout}\n{stderr}");
    }))
    .unwrap();
    (report, fs::read_to_string(&patch).unwrap_or_default())
}

/// C5 over a wrap whose second stay run holds a conditional group that
/// `third.cpp` skips. `second.cpp` takes the scope-changing arm, so every cut
/// of the wrap rests on A8. The planner keeps the whole group inside one
/// directive run, so every cut of the wrap sits outside the group, and in
/// each command all of them are live: the database closes the wrap as one
/// edit, and every configuration still compiles. A wrap whose cuts differ in
/// liveness within one command (`close_groups`, unit tests) is refused.
#[test]
fn a8_closes_a_wrap_as_one_edit() {
    let header = format!(
        "{SCOPE_ARM}namespace legacy {{\ninline int move() {{ return 1; }}\n\
         inline int keep_a() {{ return 2; }}\ninline int move_b() {{ return 3; }}\n\
         #ifndef SKIP_TAIL\ninline int keep_c() {{ return 4; }}\ninline int move_d() {{ return 5; }}\n\
         #endif\n}}\n"
    );
    let uses = "{ return legacy::move() + legacy::keep_a() + legacy::move_b(); }\n";
    let units = [
        ("first", format!("#include \"h.h\"\nint first() {uses}"), "-UA6_SCOPE"),
        ("second", format!("#include \"h.h\"\nint second() {uses}"), "-DA6_SCOPE"),
        (
            "third",
            "#define SKIP_TAIL\n#include \"h.h\"\nint third() { return legacy::move(); }\n"
                .to_owned(),
            "",
        ),
    ];
    let stays = "stay legacy::keep_a()\nstay legacy::keep_c()\n";
    let out = run_by(&[ORDINARY], "group", &header, &units, stays);
    let a8 = a8(&out.report);
    assert!(moved(&out.patch), "{}", out.patch);
    assert!(used_a8(&out.report));
    assert!(get_field(a8, "closed_groups").is_some_and(|n| n != &Value::Int(0)), "{a8:?}");
    assert!(array(a8, "refused_groups").is_empty(), "{a8:?}");
    assert_eq!(out.patch.matches("} namespace legacy {").count(), 2, "{}", out.patch);
}

/// The A6 fixtures' namespace (`wp217_placement.rs`): the stayer sits in an
/// anonymous namespace, so the wrap is certified by a requalification
/// session over its split segments, not by direct cuts alone.
const LEGACY_ANONYMOUS: &str = "namespace legacy {\ninline int move() { return 1; }\nnamespace {\n\
                                int stay() { return 2; }\nint other() { return 3; }\n}\n}\n";

fn anonymous_stays() -> &'static str {
    "stay legacy::(anonymous namespace)::stay()\n"
}

/// The session path. `second.cpp` executes the scope-changing arm, so the
/// fleet session over the anonymous wrap's split segments is refused there
/// (before A8 nothing moved: `wp217_placement.rs`). Both commands certify
/// the session on A8 with the same witnesses, and the wrap closes.
#[test]
fn a8_admits_an_anonymous_wrap_through_its_session() {
    let header = format!("{SCOPE_ARM}{LEGACY_ANONYMOUS}");
    let units = [
        ("first", format!("#include \"h.h\"\nint first() {USES}"), "-UA6_SCOPE"),
        ("second", format!("#include \"h.h\"\nint second() {USES}"), "-DA6_SCOPE"),
    ];
    let out = run("session", &header, &units, anonymous_stays());
    let a8 = a8(&out.report);
    assert!(moved(&out.patch), "{}", out.patch);
    assert!(used_a8(&out.report));
    assert!(array(a8, "refused").is_empty(), "{a8:?}");
    assert!(out.patch.contains("namespace legacy { namespace { int stay()"), "{}", out.patch);
    assert_eq!(out.patch.matches("acme::move()").count(), 2, "{}", out.patch);
}

/// The session path with the main gain's shape: `second.cpp` reads the
/// header but skips the namespace, so the session's positions are dead
/// there and only `first.cpp` carries the obligation (C3).
#[test]
fn a8_admits_a_session_whose_refusing_command_has_it_dead() {
    let header = format!("{SCOPE_ARM}#ifndef A6_SCOPE\n{LEGACY_ANONYMOUS}#endif\n");
    let units = [
        ("first", format!("#include \"h.h\"\nint first() {USES}"), "-UA6_SCOPE"),
        ("second", "#include \"h.h\"\nint second() { return 0; }\n".to_owned(), "-DA6_SCOPE"),
    ];
    let out = run("session-dead", &header, &units, anonymous_stays());
    let a8 = a8(&out.report);
    assert!(moved(&out.patch), "{}", out.patch);
    assert!(used_a8(&out.report));
    assert!(array(a8, "refused").is_empty(), "{a8:?}");
}
