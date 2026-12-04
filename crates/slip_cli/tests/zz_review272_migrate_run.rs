//! Review 272 probes (not for merge): `slip migrate run` evidence paths.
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
    let dir = base.join(format!("zz-review272-{}-{name}", std::process::id()));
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
    let mut args: Vec<OsString> = [
        "migrate", "run", "--db",
    ]
    .iter()
    .map(OsString::from)
    .collect();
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

#[test]
fn zz_review272_s1_map_failure_is_not_summarised_as_clean_unedited() {
    let root = test_root("s1");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    // relocate_refusals::sf_b2_nested_opening_read_under_two_views_fails_closed:
    // b.cpp's round-1 map fails closed with `unplanned_refusal` at sub.h:3:1.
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
    let summary = run_migrate(&root, &src, &["a.cpp", "b.cpp"], Some("stay legacy::sub::s()\n"));
    eprintln!("{}", json::write_pretty(&summary).unwrap());
    let rounds = get_field(&summary, "rounds").unwrap();
    let Value::Array(rs) = rounds else { panic!() };
    let unparsed_any = rs
        .iter()
        .any(|r| matches!(get_field(r, "unparsed"), Some(Value::Int(n)) if *n > 0));
    let b = unit(&summary, "/b.cpp");
    let edited = matches!(get_field(b, "edited"), Some(Value::Bool(true)));
    let refusals = strs(b, "refusal_reasons");
    let indet = strs(b, "indeterminate_causes");
    eprintln!("unparsed_any={unparsed_any} b: edited={edited} refusals={refusals:?} indet={indet:?}");
    assert!(unparsed_any, "precondition: some round-N map failed (b.cpp)");
    // The xtask classifier makes `edited == false`, round0 ok, no refusal, no
    // indeterminate cause into `unchanged`. A unit whose plan failed must carry a cause.
    assert!(
        edited || !refusals.is_empty() || !indet.is_empty(),
        "WA: b.cpp's map failed closed but the summary reads as a clean unedited unit \
         (xtask classifies it `unchanged`)"
    );
}

#[test]
fn zz_review272_s2_unit_edited_only_through_header_is_edited() {
    let root = test_root("s2");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("h.h"), "#pragma once\nnamespace legacy {\ninline int f() { return 1; }\n}\n")
        .unwrap();
    fs::write(src.join("d.cpp"), "#include \"h.h\"\nint g() { return 0; }\n").unwrap();
    fs::write(src.join("e.cpp"), "#include \"h.h\"\nint e() { return legacy::f(); }\n").unwrap();
    let summary = run_migrate(&root, &src, &["d.cpp", "e.cpp"], None);
    eprintln!("{}", json::write_pretty(&summary).unwrap());
    let d = unit(&summary, "/d.cpp");
    assert_eq!(get_field(d, "edited"), Some(&Value::Bool(true)), "header-only edit not seen");
}
