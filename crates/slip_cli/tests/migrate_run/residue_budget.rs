use super::*;

fn pairs(args: &mut Vec<OsString>, values: &[(&str, &Path)]) {
    for (flag, path) in values {
        args.extend([OsString::from(flag), path.as_os_str().to_os_string()]);
    }
}

fn migrate(root: &Path, sites: usize, budget: Option<u64>) -> Value {
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        src.join("h.h"),
        "#pragma once\ninline namespace legacy { inline int s() { return 0; } }\n",
    )
    .unwrap();
    let mut bad = String::from(
        "#include \"h.h\"\n#define CALL_S s()\nnamespace legacy { inline int m() { return 1; } }\n",
    );
    if sites == 2 {
        bad.push_str("#define CALL_S_AGAIN s()\n");
        bad.push_str("inline int u() { return CALL_S + CALL_S_AGAIN; }\n");
    } else {
        bad.push_str("inline int u() { return CALL_S; }\n");
    }
    fs::write(src.join("bad.cpp"), bad).unwrap();
    fs::write(src.join("good.cpp"), "namespace legacy { int independent() { return 1; } }\n")
        .unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["bad.cpp", "good.cpp"]);
    let policy = root.join("policy.txt");
    fs::write(&policy, "stay legacy::s()\n").unwrap();
    let summary = root.join("summary.json");
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    pairs(
        &mut args,
        &[
            ("--db", &cdb),
            ("--owned", &src),
            ("--policy", &policy),
            ("--store", &root.join("store")),
            ("--summary", &summary),
            ("--declared", &root.join("declared.decl")),
            ("--patch", &root.join("final.patch")),
        ],
    );
    if let Some(n) = budget {
        args.extend([OsString::from("--residue-budget"), OsString::from(n.to_string())]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "migrate: {out}{err}");
    json::parse(&fs::read(summary).unwrap()).unwrap()
}

fn assert_refused(root: &Path, summary: &Value) {
    assert_eq!(get_str(summary, "stop_reason"), Some("pin_none"), "{summary:?}");
    assert_eq!(get_str(summary, "plan_state"), Some("refused"), "{summary:?}");
    assert!(get_field(summary, "residue").is_none(), "{summary:?}");
    assert_eq!(get_field(summary, "overlay"), Some(&Value::Null), "{summary:?}");
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

#[test]
fn residue_budget_zero_preserves_refusal_and_one_site_has_a_verify_veto() {
    let root = test_root("residue-one");
    assert_refused(&root, &migrate(&root, 1, Some(0)));
    let summary = migrate(&root, 1, Some(1));
    assert_eq!(get_str(&summary, "stop_reason"), Some("residue"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("residue"), "{summary:?}");
    assert!(fs::read_to_string(root.join("final.patch")).unwrap().contains("namespace acme"));
    let sites = get_field(&summary, "residue").and_then(Value::as_array).unwrap();
    let [site] = sites else { panic!("expected one residue site: {sites:?}") };
    assert!(get_str(site, "path").unwrap().ends_with("/bad.cpp"), "{site:?}");
    assert_eq!(get_u64(site, "lo").zip(get_u64(site, "hi")).map(|(lo, hi)| hi - lo), Some(1));
    assert_eq!(
        get_field(site, "reasons"),
        Some(&Value::Array(vec![Value::Str("inline_view".into())]))
    );
    let observers = get_field(site, "observers").and_then(Value::as_array).unwrap();
    let [observer] = observers else { panic!("expected one observing TU: {observers:?}") };
    let plan = get_str(&summary, "plan").unwrap();
    let overlay = get_str(&summary, "overlay").unwrap();
    let store = root.join("store");
    let mut args = os(&["parse", "--plan", plan, "-j", "1"]);
    pairs(&mut args, &[("--owned", &root.join("src")), ("--store", &store)]);
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "parse: {out}{err}");
    let report = root.join("verify.json");
    let mut args = os(&["verify", "--plan", plan, "--overlay", overlay, "-j", "1"]);
    pairs(
        &mut args,
        &[("--store", &store), ("--declared", &root.join("declared.decl")), ("--report", &report)],
    );
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 4, "verify: {out}{err}");
    let report = json::parse(&fs::read(report).unwrap()).unwrap();
    let not_verified = get_field(&report, "not_verified").and_then(Value::as_array).unwrap();
    let [unit] = not_verified else { panic!("expected one unverified TU: {report:?}") };
    assert_eq!(get_field(unit, "observer"), Some(observer), "{report:?}");
    assert_eq!(get_str(unit, "state"), Some("unverifiable"), "{report:?}");
    assert_eq!(get_str(unit, "message"), Some("residue"), "{report:?}");
    assert_eq!(
        get_field(unit, "independent").and_then(|evidence| get_str(evidence, "state")),
        Some("unchanged"),
        "{report:?}"
    );
    let counts = get_field(&report, "observers").unwrap();
    assert_eq!(get_u64(counts, "verified"), Some(1), "{report:?}");
    assert_eq!(get_u64(counts, "verified_by_outcome"), Some(0), "{report:?}");
}

#[test]
fn residue_budget_counts_each_physical_site_and_withholds_over_budget() {
    let root = test_root("residue-two");
    assert_refused(&root, &migrate(&root, 2, Some(1)));
    let summary = migrate(&root, 2, Some(2));
    assert_eq!(get_str(&summary, "stop_reason"), Some("residue"), "{summary:?}");
    assert_eq!(get_field(&summary, "residue").and_then(Value::as_array).unwrap().len(), 2);
}

#[test]
fn wp474_without_a_budget_only_the_refusing_reader_stays() {
    let root = test_root("wp474-isolated");
    let summary = migrate(&root, 1, None);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("namespace acme { int independent"), "{patch}");
    assert!(!patch.contains("bad.cpp") && !patch.contains("h.h"), "{patch}");
    assert_eq!(get_str(&summary, "plan_state"), Some("partial"), "{summary:?}");
    let frozen = get_field(&summary, "frozen_observers").and_then(Value::as_array).unwrap();
    assert_eq!(frozen.len(), 1);
    assert_eq!(get_str(&frozen[0], "cause"), Some("inline_view"));
    assert!(get_str(&frozen[0], "main_path").unwrap().ends_with("/bad.cpp"));
    let gate = get_field(rounds_of(&summary).last().unwrap(), "publication").unwrap();
    assert_eq!(get_field(gate, "checked"), Some(&Value::Bool(true)));
    assert_eq!(get_field(gate, "rejected"), Some(&Value::Array(vec![])));
    assert_eq!(get_u64(gate, "unverified"), Some(0));
}
