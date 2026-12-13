//! Review probes (package 189): exact residue range and entity; residue in a
//! shared header marks every observing unit, in the summary and in verify.
use super::*;

fn pairs(args: &mut Vec<OsString>, values: &[(&str, &Path)]) {
    for (flag, path) in values {
        args.extend([OsString::from(flag), path.as_os_str().to_os_string()]);
    }
}

fn run(root: &Path, files: &[(&str, &str)], tus: &[&str], budget: u64) -> Value {
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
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
    args.extend([OsString::from("--residue-budget"), OsString::from(budget.to_string())]);
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "migrate: {out}{err}");
    json::parse(&fs::read(summary).unwrap()).unwrap()
}

fn verify(root: &Path, summary: &Value) -> Value {
    let plan = get_str(summary, "plan").unwrap();
    let overlay = get_str(summary, "overlay").unwrap();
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
    eprintln!("verify exit {code}: {out}{err}");
    json::parse(&fs::read(report).unwrap()).unwrap()
}

fn observer_of(summary: &Value, main: &str) -> Value {
    get_field(summary, "units")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .find(|u| get_str(u, "main_path").is_some_and(|p| p.ends_with(main)))
        .and_then(|u| get_field(u, "observer"))
        .cloned()
        .unwrap_or_else(|| panic!("no unit {main}: {summary:?}"))
}

const H: &str = "#pragma once\ninline namespace legacy { inline int s() { return 0; } }\n";

#[test]
fn zz_residue_range_is_the_written_token_and_names_its_entity() {
    let root = test_root("zz-residue-range");
    let bad = "#include \"h.h\"\n#define CALL_S s()\nnamespace legacy { inline int m() { return 1; } }\ninline int u() { return CALL_S; }\n";
    let good = "namespace legacy { int independent() { return 1; } }\n";
    let summary = run(
        &root,
        &[("h.h", H), ("bad.cpp", bad), ("good.cpp", good)],
        &["bad.cpp", "good.cpp"],
        1,
    );
    eprintln!("summary residue: {:?}", get_field(&summary, "residue"));
    let sites = get_field(&summary, "residue").and_then(Value::as_array).unwrap();
    let [site] = sites else { panic!("{sites:?}") };
    let (lo, hi) = (get_u64(site, "lo").unwrap() as usize, get_u64(site, "hi").unwrap() as usize);
    assert_eq!(
        &bad.as_bytes()[lo..hi],
        b"s",
        "the range is the macro body's written `s`: {site:?}"
    );
    let expected = get_field(site, "expected_entities").and_then(Value::as_array).unwrap();
    assert_eq!(expected.len(), 1, "the reference's recorded key is listed: {site:?}");
}

#[test]
fn zz_residue_in_a_shared_header_marks_every_reader() {
    let root = test_root("zz-residue-header");
    let bad_h = "#pragma once\n#include \"h.h\"\n#define CALL_S s()\nnamespace legacy { inline int m() { return 1; } }\ninline int u() { return CALL_S; }\n";
    let a = "#include \"bad.h\"\nint a() { return u(); }\n";
    let b = "#include \"bad.h\"\nint b() { return u() + 1; }\n";
    let c = "namespace legacy { int independent() { return 1; } }\n";
    let summary = run(
        &root,
        &[("h.h", H), ("bad.h", bad_h), ("a.cpp", a), ("b.cpp", b), ("c.cpp", c)],
        &["a.cpp", "b.cpp", "c.cpp"],
        1,
    );
    eprintln!(
        "stop {:?} residue {:?}",
        get_str(&summary, "stop_reason"),
        get_field(&summary, "residue")
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("residue"), "{summary:?}");
    let sites = get_field(&summary, "residue").and_then(Value::as_array).unwrap();
    let [site] = sites else { panic!("{sites:?}") };
    assert!(get_str(site, "path").unwrap().ends_with("/bad.h"), "{site:?}");
    let observers = get_field(site, "observers").and_then(Value::as_array).unwrap();
    let (oa, ob, oc) = (
        observer_of(&summary, "a.cpp"),
        observer_of(&summary, "b.cpp"),
        observer_of(&summary, "c.cpp"),
    );
    assert!(observers.contains(&oa) && observers.contains(&ob), "{observers:?}");
    assert!(!observers.contains(&oc), "{observers:?}");
    let report = verify(&root, &summary);
    let not_verified = get_field(&report, "not_verified").and_then(Value::as_array).unwrap();
    for o in [&oa, &ob] {
        let row = not_verified.iter().find(|r| get_field(r, "observer") == Some(o));
        let row = row.unwrap_or_else(|| panic!("{o:?} not marked: {report:?}"));
        assert_eq!(get_str(row, "message"), Some("residue"), "{row:?}");
    }
    let counts = get_field(&report, "observers").unwrap();
    assert_eq!(get_u64(counts, "verified"), Some(1), "only c.cpp: {report:?}");
}
