use super::{
    Path, Value, clang_runs_fixture, fs, get_str, json, oracle, os, run_slip_env, test_root,
    wp343_publish_overlay, write_cdb,
};
use slip_model::Digest;
use slip_model::verdict::VerifyFedPin;

fn judged_attempt(root: &Path, src: &Path, db: &Path, pins: Option<&Path>) -> (Value, Value) {
    fs::create_dir(root).unwrap();
    let migrate = root.join("migrate-store");
    let verify = root.join("verify-store");
    let summary = root.join("summary.json");
    let declared = root.join("declared.decl");
    let vfs = root.join("vfs.json");
    let report = root.join("verify.json");
    let readonly = src.join("dep");
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, value) in [
        ("--db", db),
        ("--owned", src),
        ("--readonly", &readonly),
        ("--store", &migrate),
        ("--summary", &summary),
        ("--declared", &declared),
        ("--vfs", &vfs),
    ] {
        args.extend([flag.into(), value.into()]);
    }
    if let Some(pins) = pins {
        args.extend(["--verify-fed-pins".into(), pins.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");

    let summary = json::parse(&fs::read(summary).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let overlay = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    let observer = summary.get("units").unwrap().as_array().unwrap()[0]
        .get("observer")
        .unwrap()
        .as_str()
        .unwrap();
    let selection = root.join("observers");
    fs::write(&selection, format!("{observer}\n")).unwrap();

    let mut parse = os(&["parse", "-j", "1"]);
    for (flag, value) in
        [("--db", db), ("--owned", src), ("--readonly", &readonly), ("--store", &verify)]
    {
        parse.extend([flag.into(), value.into()]);
    }
    let (code, out, err) = run_slip_env(&parse, None);
    assert_eq!(code, 0, "{out}\n{err}");
    let plan = out.lines().find_map(|line| line.strip_prefix("plan ")).unwrap();
    wp343_publish_overlay(&migrate, &verify, &overlay);
    let mut check = os(&[
        "verify",
        "--plan",
        plan,
        "--round",
        "1",
        "-j",
        "1",
        "--overlay",
        &overlay.to_string(),
    ]);
    for (flag, value) in [
        ("--store", &verify),
        ("--declared", &declared),
        ("--report", &report),
        ("--harness-selection", &selection),
    ] {
        check.extend([flag.into(), value.into()]);
    }
    let (code, out, err) = run_slip_env(&check, Some("1"));
    assert_eq!(code, i32::from(pins.is_none()), "{out}\n{err}");
    let report = json::parse(&fs::read(report).unwrap()).unwrap();
    (summary, report)
}

/// A moved dependent pattern selects an existing destination operator. The
/// actual verify witness can seed a new fold while a second unit still moves.
#[test]
fn wp421_binding_witness_stays_the_pattern_and_the_trial_verifies() {
    let root = test_root("wp421");
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    fs::write(
        src.join("dep/overload.h"),
        "enum E { E0, E1 };\nnamespace acme { int operator+(E a, int b) { return (int)a + b + 10; } }\n",
    )
    .unwrap();
    let main = src.join("main.cpp");
    let original = "#include \"dep/overload.h\"\nnamespace legacy { template<class T> int add1(T x) { return x + 1; } int spare() { return 0; } }\nint main() { return legacy::add1(E1) + legacy::spare() - 2; }\n";
    fs::write(&main, original).unwrap();
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &["main.cpp"]);
    let first = root.join("first");
    let (summary, report) = judged_attempt(&first, &src, &db, None);
    assert_eq!(get_str(&report, "verdict"), Some("not_verified"));
    assert_eq!(report.get("run_wide_failure"), Some(&Value::Bool(false)));
    let changes = report.get("binding_changes").unwrap().as_array().unwrap();
    assert_eq!(changes.len(), 1, "{changes:?}");
    let change = &changes[0];
    assert_eq!(get_str(change, "kind"), Some("selection"));
    assert_eq!(change.get("before_unit"), Some(&Value::Null));
    let digest = |key| Digest::from_hex(get_str(change, key).unwrap()).unwrap();
    let pin = VerifyFedPin {
        unit: digest("holder"),
        observer: digest("observer"),
        finding: digest("finding"),
        attempt: 0,
    };
    let sides = summary.get("sides").unwrap();
    let movers = sides.get("movers").unwrap().as_array().unwrap();
    assert_eq!(movers.len(), 2);
    assert!(movers.contains(&Value::Str(pin.unit.to_string())));
    assert!(!movers.contains(change.get("after_unit").unwrap()));

    let executable = root.join("image");
    assert_eq!(clang_runs_fixture(&main, &executable, None), 0);
    assert_eq!(clang_runs_fixture(&main, &executable, Some(&first.join("vfs.json"))), 10);
    let pins = root.join("verify-fed-pins");
    fs::write(&pins, format!("{pin}\n")).unwrap();
    let trial = root.join("trial");
    let (summary, report) = judged_attempt(&trial, &src, &db, Some(&pins));
    assert_eq!(get_str(&report, "verdict"), Some("verified"));
    let sides = summary.get("sides").unwrap();
    assert_eq!(
        sides.get("stayers").unwrap().as_array().unwrap(),
        [Value::Str(pin.unit.to_string())]
    );
    assert_eq!(sides.get("movers").unwrap().as_array().unwrap().len(), 1);
    let explain = fs::read_to_string(trial.join("migrate-store/pins-explain.1")).unwrap();
    assert!(explain.lines().any(|line| line == format!("verify-fed\t{pin}")), "{explain}");
    assert_eq!(clang_runs_fixture(&main, &executable, Some(&trial.join("vfs.json"))), 0);
    assert_eq!(fs::read_to_string(main).unwrap(), original);
}

/// The dependent call still selects the ADL function after the fold, but its
/// found set gains the moved overload. Staying that overload cures verify.
#[test]
fn wp421_candidate_witness_stays_the_gained_overload_and_the_trial_verifies() {
    let root = test_root("wp421-candidate");
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    fs::write(
        src.join("dep/overload.h"),
        "namespace adl { struct S {}; inline int f(S) { return 3; } }\nnamespace acme { template<class T> int pat(T t) { return f(t); } }\n",
    )
    .unwrap();
    let main = src.join("main.cpp");
    fs::write(
        &main,
        "namespace legacy { int f(int x) { return x; } int spare() { return 0; } }\n#include \"dep/overload.h\"\nint main() { return acme::pat(adl::S{}) + legacy::spare() - 3; }\n",
    )
    .unwrap();
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &["main.cpp"]);
    let (summary, report) = judged_attempt(&root.join("first"), &src, &db, None);
    assert_eq!(get_str(&report, "verdict"), Some("not_verified"));
    assert_eq!(report.get("run_wide_failure"), Some(&Value::Bool(false)));
    let changes = report.get("binding_changes").unwrap().as_array().unwrap();
    let [change] = changes else { panic!("expected one gained candidate, got {changes:?}") };
    assert_eq!(get_str(change, "kind"), Some("candidate"));
    assert_eq!(get_str(change, "direction"), Some("gained"));
    assert_eq!(change.get("before_unit"), Some(&Value::Null));
    assert_eq!(change.get("holder"), Some(&Value::Null));
    let digest = |key| Digest::from_hex(get_str(change, key).unwrap()).unwrap();
    let pin = VerifyFedPin {
        unit: digest("after_unit"),
        observer: digest("observer"),
        finding: digest("finding"),
        attempt: 0,
    };
    let sides = summary.get("sides").unwrap();
    let movers = sides.get("movers").unwrap().as_array().unwrap();
    assert_eq!(movers.len(), 2);
    assert!(movers.contains(&Value::Str(pin.unit.to_string())));
    assert!(!movers.contains(&Value::Str(pin.finding.to_string())));
    let executable = root.join("image");
    assert_eq!(clang_runs_fixture(&main, &executable, None), 0);
    assert_eq!(clang_runs_fixture(&main, &executable, Some(&root.join("first/vfs.json"))), 0);

    let pins = root.join("verify-fed-pins");
    fs::write(&pins, format!("{pin}\n")).unwrap();
    let (summary, report) = judged_attempt(&root.join("trial"), &src, &db, Some(&pins));
    assert_eq!(get_str(&report, "verdict"), Some("verified"));
    let sides = summary.get("sides").unwrap();
    assert_eq!(
        sides.get("stayers").unwrap().as_array().unwrap(),
        [Value::Str(pin.unit.to_string())]
    );
    assert_eq!(sides.get("movers").unwrap().as_array().unwrap().len(), 1);
    assert_eq!(clang_runs_fixture(&main, &executable, Some(&root.join("trial/vfs.json"))), 0);
}

#[test]
fn wp421_changed_callee_witness_stays_the_selected_mover() {
    let root = test_root("wp421-selected-mover");
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    fs::write(
        src.join("dep/argument.h"),
        "namespace adl { struct S {}; inline int f(...) { return 3; } }\n",
    )
    .unwrap();
    fs::write(
        src.join("dep/pattern.h"),
        "namespace acme { template<class T> int pat(T value) { return f(value); } }\n",
    )
    .unwrap();
    let main = src.join("main.cpp");
    fs::write(
        &main,
        "#include \"dep/argument.h\"\nnamespace legacy {\nint f(adl::S) { return 10; }\nint spare() { return 0; }\n}\n#include \"dep/pattern.h\"\nint main() { return acme::pat(adl::S{}) + legacy::spare() - 3; }\n",
    )
    .unwrap();
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &["main.cpp"]);
    let first = root.join("first");
    let (summary, report) = judged_attempt(&first, &src, &db, None);
    assert_eq!(report.get("run_wide_failure"), Some(&Value::Bool(false)));
    let changes = report.get("binding_changes").unwrap().as_array().unwrap();
    let [change] = changes else { panic!("expected one changed selection, got {changes:?}") };
    assert_eq!(get_str(change, "kind"), Some("selection"));
    assert_ne!(change.get("before"), change.get("after"));
    let digest = |key| Digest::from_hex(get_str(change, key).unwrap()).unwrap();
    let pin = VerifyFedPin {
        unit: digest("after_unit"),
        observer: digest("observer"),
        finding: digest("finding"),
        attempt: 0,
    };
    let movers = summary.get("sides").unwrap().get("movers").unwrap().as_array().unwrap();
    assert_eq!(movers.len(), 2);
    assert!(movers.contains(&Value::Str(pin.unit.to_string())));
    assert!(!movers.contains(change.get("before_unit").unwrap()));
    assert!(!movers.contains(change.get("holder").unwrap()));

    let executable = root.join("image");
    assert_eq!(clang_runs_fixture(&main, &executable, None), 0);
    assert_eq!(clang_runs_fixture(&main, &executable, Some(&first.join("vfs.json"))), 7);
    let pins = root.join("verify-fed-pins");
    fs::write(&pins, format!("{pin}\n")).unwrap();
    let trial = root.join("trial");
    let (summary, report) = judged_attempt(&trial, &src, &db, Some(&pins));
    assert_eq!(get_str(&report, "verdict"), Some("verified"));
    let sides = summary.get("sides").unwrap();
    assert_eq!(sides.get("movers").unwrap().as_array().unwrap().len(), 1);
    let stayers = sides.get("stayers").unwrap().as_array().unwrap();
    assert!(stayers.contains(&Value::Str(pin.unit.to_string())));
    assert_eq!(clang_runs_fixture(&main, &executable, Some(&trial.join("vfs.json"))), 0);
}

#[test]
fn wp421_an_unpaired_callee_change_keeps_its_verify_rejection() {
    let root = test_root("wp421-ordinary");
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    fs::write(
        src.join("dep/overload.h"),
        "namespace other { struct Q {}; }\nnamespace acme { inline int f(other::Q, int) { return 9; } }\n",
    )
    .unwrap();
    let main = src.join("main.cpp");
    fs::write(
        &main,
        "#include \"dep/overload.h\"\nnamespace legacy {\nint f(other::Q, long) { return 2; }\nint spare() { return 0; }\n}\nint use() { return legacy::f(other::Q{}, 1); }\nint main() { return use() + legacy::spare() - 2; }\n",
    )
    .unwrap();
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &["main.cpp"]);
    let first = root.join("first");
    let (_, report) = judged_attempt(&first, &src, &db, None);
    let executable = root.join("image");
    assert_eq!(clang_runs_fixture(&main, &executable, None), 0);
    assert_eq!(clang_runs_fixture(&main, &executable, Some(&first.join("vfs.json"))), 7);
    assert_eq!(get_str(&report, "verdict"), Some("not_verified"));
    assert_eq!(report.get("run_wide_failure"), Some(&Value::Bool(true)));
    assert_eq!(report.get("binding_changes"), Some(&Value::Array(Vec::new())));
    let findings = report.get("findings").unwrap().get("groups").unwrap().as_array().unwrap();
    let [finding] = findings else { panic!("expected the changed callee, got {findings:?}") };
    assert_eq!(get_str(finding, "kind"), Some("changed"));
    assert_eq!(get_str(finding, "name"), Some("use()"));
}
