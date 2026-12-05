//! Review 272 r1 probes (not for merge): `slip migrate run` evidence paths.
//!
//! S1: a unit whose round >= 1 map fails closed (SF-B2 `unplanned_refusal`) must not be
//!     summarised as "unedited with no refusal and no indeterminate cause", which the
//!     xtask classifier turns into `unchanged` (absence of evidence read as success).
//! S2: a unit edited only through an included header is `edited` (positive check).

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use slip_model::json::{self, Value};

fn test_root(name: &str) -> PathBuf {
    let base = std::env::var_os("SLIP_TEST_ROOT").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = base.join(format!("zz-review272r3-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    slip_spelling::real_path(&dir).unwrap()
}

fn find_clangxx() -> PathBuf {
    for candidate in ["clang++-19", "clang++"] {
        if let Some(paths) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&paths) {
                let p = dir.join(candidate);
                if p.is_file() {
                    return p;
                }
            }
        }
    }
    panic!("clang++ not found");
}

fn write_cdb(dir: &Path, compiler: &Path, files: &[&str]) -> PathBuf {
    let dir_s = dir.to_string_lossy();
    let cc = compiler.to_string_lossy();
    let entries: Vec<String> = files
        .iter()
        .map(|f| {
            let abs = format!("{dir_s}/{f}");
            format!(
                "  {{\"directory\": \"{dir_s}\", \"file\": \"{abs}\", \"arguments\": [\"{cc}\", \"-std=c++20\", \"-I{dir_s}\", \"-c\", \"{abs}\"]}}"
            )
        })
        .collect();
    let db = dir.join("compile_commands.json");
    fs::write(&db, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
    db
}

fn get_field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    let Value::Object(entries) = v else { return None };
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn strs(v: &Value, key: &str) -> Vec<String> {
    match get_field(v, key) {
        Some(Value::Array(xs)) => xs
            .iter()
            .filter_map(|x| if let Value::Str(s) = x { Some(s.clone()) } else { None })
            .collect(),
        _ => Vec::new(),
    }
}

fn run_migrate(root: &Path, src: &Path, files: &[&str], policy: Option<&str>) -> Value {
    let cdb = write_cdb(src, &find_clangxx(), files);
    let summary = root.join("summary.json");
    let mut args: Vec<OsString> = ["migrate", "run", "--db"].iter().map(OsString::from).collect();
    args.push(cdb.into());
    for a in ["--from", "legacy", "--to", "acme", "--owned"] {
        args.push(a.into());
    }
    args.push(src.into());
    args.push("--store".into());
    args.push(root.join("store").into());
    args.push("--rounds-dir".into());
    args.push(root.join("rounds").into());
    args.push("--summary".into());
    args.push(summary.clone().into());
    args.push("--vfs".into());
    args.push(root.join("vfs.json").into());
    args.push("-j".into());
    args.push("1".into());
    if let Some(p) = policy {
        let pf = root.join("policy.txt");
        fs::write(&pf, p).unwrap();
        args.push("--policy".into());
        args.push(pf.into());
    }
    let out = Command::new(env!("CARGO_BIN_EXE_slip"))
        .args(&args)
        .env("SLIP_HARNESS", "1")
        .output()
        .unwrap();
    let so = String::from_utf8_lossy(&out.stdout);
    let se = String::from_utf8_lossy(&out.stderr);
    eprintln!("status={:?}\nstdout={so}\nstderr={se}", out.status);
    assert!(out.status.success(), "migrate run failed");
    json::parse(&fs::read(&summary).unwrap()).unwrap()
}

fn unit<'a>(summary: &'a Value, suffix: &str) -> &'a Value {
    let Some(Value::Array(units)) = get_field(summary, "units") else { panic!("no units") };
    units
        .iter()
        .find(|u| matches!(get_field(u, "main_path"), Some(Value::Str(p)) if p.ends_with(suffix)))
        .unwrap_or_else(|| panic!("no unit {suffix}"))
}

fn get_u64(v: &Value, key: &str) -> Option<u64> {
    match get_field(v, key) {
        Some(Value::Int(n)) => u64::try_from(*n).ok(),
        _ => None,
    }
}

fn s1_fixture(root: &Path) -> PathBuf {
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        src.join("sub.h"),
        "namespace sub {\ninline int f() { return 1; }\ninline int s() { return 2; }\n}\n",
    )
    .unwrap();
    fs::write(
        src.join("a.cpp"),
        "namespace legacy {\n#include \"sub.h\"\n}\nint ua() { return legacy::sub::f(); }\n",
    )
    .unwrap();
    fs::write(
        src.join("b.cpp"),
        "namespace legacy {\nnamespace w {\n#include \"sub.h\"\n}\n}\nint ub() { return legacy::w::sub::f(); }\n",
    )
    .unwrap();
    src
}

/// Old S1, re-run: b.cpp's failed map must carry a refusal (both the cumulative and,
/// when the failure is in the final round, the final-round list the xtask reads for
/// edited units), and no round with unparsed > 0 may stop `refusal_free`.
#[test]
fn zz_review272r3_r2_r1_s1_map_failure_carries_refusal() {
    let root = test_root("s1");
    let src = s1_fixture(&root);
    let summary = run_migrate(&root, &src, &["a.cpp", "b.cpp"], Some("stay legacy::sub::s()\n"));
    eprintln!("{}", json::write_pretty(&summary).unwrap());
    let Some(Value::Array(rs)) = get_field(&summary, "rounds") else { panic!() };
    let b = unit(&summary, "/b.cpp");
    let edited = matches!(get_field(b, "edited"), Some(Value::Bool(true)));
    let last_unparsed = get_u64(rs.last().unwrap(), "unparsed").unwrap();
    eprintln!(
        "b: edited={edited} refusals={:?} final={:?} last_unparsed={last_unparsed} stop={:?}",
        strs(b, "refusal_reasons"),
        strs(b, "final_refusal_reasons"),
        get_field(&summary, "stop_reason")
    );
    assert!(rs.iter().any(|r| get_u64(r, "unparsed").unwrap() > 0));
    assert!(!strs(b, "refusal_reasons").is_empty());
    if last_unparsed > 0 {
        assert!(strs(b, "final_refusal_reasons").iter().any(|r| r == "unplanned_refusal"));
    }
    for r in rs {
        if get_u64(r, "unparsed").unwrap() > 0 {
            assert_ne!(get_field(r, "stop_reason"), Some(&Value::Str("refusal_free".into())));
        }
    }
    assert_ne!(get_field(&summary, "stop_reason"), Some(&Value::Str("refusal_free".into())));
}

/// Old S2, re-run.
#[test]
fn zz_review272r3_r2_r1_s2_header_only_edit_is_edited() {
    let root = test_root("s2");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        src.join("h.h"),
        "#pragma once\nnamespace legacy {\ninline int f() { return 1; }\n}\n",
    )
    .unwrap();
    fs::write(src.join("d.cpp"), "#include \"h.h\"\nint g() { return 0; }\n").unwrap();
    fs::write(src.join("e.cpp"), "#include \"h.h\"\nint e() { return legacy::f(); }\n").unwrap();
    let summary = run_migrate(&root, &src, &["d.cpp", "e.cpp"], None);
    let d = unit(&summary, "/d.cpp");
    assert_eq!(get_field(d, "edited"), Some(&Value::Bool(true)));
}

/// MF-3: every phase of a real run reports a child/worker peak (non-zero).
#[test]
fn zz_review272r3_r2_r1_mf3_phases_report_worker_peaks() {
    let root = test_root("mf3");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        src.join("h.h"),
        "#pragma once\nnamespace legacy {\ninline int f() { return 1; }\n}\n",
    )
    .unwrap();
    fs::write(src.join("e.cpp"), "#include \"h.h\"\nint e() { return legacy::f(); }\n").unwrap();
    let summary = run_migrate(&root, &src, &["e.cpp"], None);
    let phases = get_field(&summary, "phases").expect("phases");
    let mut zero = Vec::new();
    for name in ["survey", "plan", "coordinator"] {
        let p = get_field(phases, name).unwrap();
        let rss = get_u64(p, "peak_rss_max").unwrap();
        eprintln!("{name}: peak_rss={rss}");
        if rss == 0 {
            zero.push(name);
        }
    }
    assert!(zero.is_empty(), "phases with zero peak: {zero:?}");
}

/// MF-3 / warm store: a second run against the same store re-uses round-0 shards;
/// the survey phase then reports peak_rss 0 (no worker ran). Observational.
#[test]
fn zz_review272r3_r2_r1_mf3_warm_store_survey_peak() {
    let root = test_root("mf3warm");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        src.join("h.h"),
        "#pragma once\nnamespace legacy {\ninline int f() { return 1; }\n}\n",
    )
    .unwrap();
    fs::write(src.join("e.cpp"), "#include \"h.h\"\nint e() { return legacy::f(); }\n").unwrap();
    let _ = run_migrate(&root, &src, &["e.cpp"], None);
    let second = run_migrate(&root, &src, &["e.cpp"], None);
    let p = get_field(get_field(&second, "phases").unwrap(), "survey").unwrap();
    eprintln!(
        "warm survey peak_rss_max={:?} sum={:?}",
        get_u64(p, "peak_rss_max"),
        get_u64(p, "peak_rss_sum")
    );
}

/// SF-5 named case: S1 a.cpp after two rounds. Print what the xtask reads.
#[test]
fn zz_review272r3_r2_sf5_s1_a_cpp() {
    let root = test_root("sf5");
    let src = s1_fixture(&root);
    let summary = run_migrate(&root, &src, &["a.cpp", "b.cpp"], Some("stay legacy::sub::s()\n"));
    let a = unit(&summary, "/a.cpp");
    let Some(Value::Array(rs)) = get_field(&summary, "rounds") else { panic!() };
    eprintln!(
        "SF5 a.cpp: edited={:?} refusal_reasons={:?} final={:?} final_map_failed={:?} overlay={:?} stop={:?} round_edits={:?}",
        get_field(a, "edited"),
        strs(a, "refusal_reasons"),
        strs(a, "final_refusal_reasons"),
        get_field(a, "final_map_failed"),
        get_field(&summary, "overlay"),
        get_field(&summary, "stop_reason"),
        rs.iter()
            .map(|r| (get_u64(r, "edits"), get_field(r, "edit_set_state").cloned()))
            .collect::<Vec<_>>()
    );
    // xtask classify for an unedited unit: first cumulative reason.
    let edited = matches!(get_field(a, "edited"), Some(Value::Bool(true)));
    if !edited {
        assert_ne!(
            strs(a, "refusal_reasons").first().map(String::as_str),
            Some("stay_not_honoured"),
            "xtask will report a.cpp refused:stay_not_honoured (round-1 cause, resolved by the pin)"
        );
    }
}
