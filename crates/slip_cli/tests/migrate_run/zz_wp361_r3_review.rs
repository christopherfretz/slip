//! Review probes, WP-361 round 3: the directive fallback set where the shared
//! text is a source file another unit includes, and with three includers.
use super::*;

const DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace yaml { int stays_yaml(); }\n\
    namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";
const OWN_YAML: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\n\
    namespace yaml {\n\nint stays_yaml();\n\n}\n}\n";

fn pin_none(summary: &Value) -> u64 {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { return 0 };
    rounds
        .iter()
        .map(|r| match get_field(r, "pin_none_by_reason") {
            Some(Value::Object(m)) => m
                .iter()
                .map(|(_, v)| if let Value::Int(n) = v { u64::try_from(*n).unwrap_or(0) } else { 0 })
                .sum(),
            _ => 0,
        })
        .sum()
}

fn check(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Value, Value) {
    let (patch, report, summary, clang) = run_soft(tag, files, tus, false);
    let shown = format!(
        "{tag}\n--- summary\n{summary:?}\n--- clang failures {clang:?}\n--- report {report:?}\n--- patch\n{patch}"
    );
    eprintln!("{shown}");
    assert!(
        clang.is_empty() || get_str(&report, "verdict") != Some("verified"),
        "WRONG (verify accepts, clang rejects): {shown}"
    );
    assert!(clang.is_empty(), "clang rejects a post-image: {shown}");
    assert_eq!(pin_none(&summary), 0, "PIN_NONE: {shown}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{shown}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{shown}");
    assert!(patch.contains("namespace acme"), "nothing moved: {shown}");
    (patch, report, summary)
}

/// F3's shape with a contest: `a.cpp`'s own follower `using namespace yaml;`
/// (rooted by `a.cpp`), and `b.cpp` includes `a.cpp` where `yaml` names `::yaml`
/// (a unity-style include that skips `a.cpp`'s `using namespace legacy;`).
#[test]
fn zz_wp361_r3_main_file_follower_contested_by_an_includer() {
    let a = "#include \"own.h\"\n#ifndef IN_B\nusing namespace legacy;\n#endif\nusing namespace yaml;\n\
             #ifndef IN_B\nnamespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n#endif\n";
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_YAML),
        ("a.cpp", a),
        (
            "b.cpp",
            "namespace yaml { int b_yaml(); }\n#define IN_B\n#include \"a.cpp\"\nint user2() { return b_yaml(); }\n",
        ),
    ];
    let (patch, _, _) = check("r3-incl-contest", &files, &["a.cpp", "b.cpp"]);
    assert!(patch.contains("+namespace acme { int owned_fn() { return 1; } }"), "{patch}");
}

/// F4's shape where the shared text is a source file: `a.cpp` holds the root
/// directive and the follower (rooted by `a.cpp`); `b.cpp` includes `a.cpp` and
/// adds a macro-spelled follower, so `b.cpp` demotes the pair `a.cpp` writes.
#[test]
fn zz_wp361_r3_main_file_pair_demoted_by_an_includer() {
    let a = "#include \"own.h\"\nusing namespace legacy;\nusing namespace yaml;\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n";
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_YAML),
        ("a.cpp", a),
        (
            "b.cpp",
            "#include \"a.cpp\"\n#define YNS yaml\nusing namespace YNS;\nint user2() { return user() + stays_yaml(); }\n",
        ),
    ];
    check("r3-incl-demote", &files, &["a.cpp", "b.cpp"]);
}

/// Three includers of a shared root directive: `a.cpp` roots its own follower,
/// `b.cpp` demotes the pair (macro-spelled follower in `fol.h`), and `c.cpp`
/// roots a header follower (`fol2.h`); twelve more movers in `d.cpp`.
#[test]
fn zz_wp361_r3_three_includers_one_demotes() {
    let mut own = String::from(OWN_YAML.strip_suffix("}\n").unwrap());
    let mut defs = String::from("#include \"own.h\"\nnamespace legacy {\n");
    for i in 0..12 {
        writeln!(own, "int m{i}();").unwrap();
        writeln!(defs, "int m{i}() {{ return {i}; }}").unwrap();
    }
    own.push_str("}\n");
    defs.push_str("}\n");
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", own.as_str()),
        ("uses.h", "#pragma once\n#include \"own.h\"\nusing namespace legacy;\n"),
        ("fol.h", "#pragma once\n#define YAML_NS yaml\nusing namespace YAML_NS;\n"),
        ("fol2.h", "#pragma once\nusing namespace yaml;\n"),
        (
            "a.cpp",
            "#include \"uses.h\"\nusing namespace yaml;\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
        ),
        (
            "b.cpp",
            "#include \"uses.h\"\n#include \"fol.h\"\nint user2() { return owned_fn() + stays_yaml(); }\n",
        ),
        (
            "c.cpp",
            "#include \"uses.h\"\n#include \"fol2.h\"\nint user3() { return m0() + stays_yaml(); }\n",
        ),
        ("d.cpp", defs.as_str()),
    ];
    let (patch, _, _) = check("r3-three", &files, &["a.cpp", "b.cpp", "c.cpp", "d.cpp"]);
    assert!(patch.contains("+namespace acme {\n int m0() {"), "rest of legacy did not move: {patch}");
}


/// F4's mechanism with a use in the shared text: `uses.h` holds the root
/// directive and an inline function that calls the mover `owned_fn`. `a.cpp`
/// roots its follower and writes the pair (so it keeps `owned_fn()` as written);
/// `b.cpp` demotes the pair (macro-spelled follower in `fol.h`), so it
/// requalifies the same call. Twelve more movers in `c.cpp`. On main both
/// includers demote and agree, and `owned_fn` moves.
#[test]
fn zz_wp361_r3_shared_use_under_a_demoted_pair() {
    let mut own = String::from(OWN_YAML.strip_suffix("}\n").unwrap());
    let mut defs = String::from("#include \"own.h\"\nnamespace legacy {\n");
    for i in 0..12 {
        writeln!(own, "int m{i}();").unwrap();
        writeln!(defs, "int m{i}() {{ return {i}; }}").unwrap();
    }
    own.push_str("}\n");
    defs.push_str("}\n");
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", own.as_str()),
        (
            "uses.h",
            "#pragma once\n#include \"own.h\"\nusing namespace legacy;\n\
             inline int shared_use() { return owned_fn(); }\n",
        ),
        ("fol.h", "#pragma once\n#define YAML_NS yaml\nusing namespace YAML_NS;\n"),
        (
            "a.cpp",
            "#include \"uses.h\"\nusing namespace yaml;\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return shared_use() + dep_anchor() + stays_yaml(); }\n",
        ),
        (
            "b.cpp",
            "#include \"uses.h\"\n#include \"fol.h\"\nint user2() { return shared_use() + stays_yaml(); }\n",
        ),
        ("c.cpp", defs.as_str()),
    ];
    let (patch, _, summary) = check("r3-shared-use", &files, &["a.cpp", "b.cpp", "c.cpp"]);
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "a mover main moves is pinned: {summary:?}\n{patch}");
    assert!(patch.contains("+namespace acme { int owned_fn() { return 1; } }"), "owned_fn stays (main moves it): {patch}");
}

/// A copy of `wp343_run_edited` that records Clang failures instead of
/// panicking, so verify still runs and its verdict can be read.
#[allow(clippy::too_many_lines)]
fn run_soft(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    every_edited: bool,
) -> (String, Value, Value, Vec<String>) {
    let mut clang_fail: Vec<String> = Vec::new();
    let root = test_root(&format!("wp343-{tag}"));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let clangxx = oracle::oracle();
    let cdb = write_cdb(&src, clangxx.as_command_word(), tus);
    let migrate_store = root.join("migrate-store");
    let verify_store = root.join("verify-store");
    let (patch, vfs, decl, summary, report) = (
        root.join("final.patch"),
        root.join("vfs.json"),
        root.join("declared.decl"),
        root.join("summary.json"),
        root.join("verify-report.json"),
    );
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &migrate_store),
        ("--patch", &patch),
        ("--vfs", &vfs),
        ("--declared", &decl),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate run: {out}\n{err}");
    let patch_text = fs::read_to_string(&patch).unwrap_or_default();
    for tu in tus {
        let output = clangxx
            .compile()
            .args(["-std=c++20", "-fsyntax-only"])
            .arg(format!("-I{}", src.display()))
            .arg("-ivfsoverlay")
            .arg(&vfs)
            .arg(src.join(tu))
            .output()
            .unwrap();
        if !output.status.success() {
            clang_fail.push(format!("{tu}: {}", String::from_utf8_lossy(&output.stderr)));
        }
    }
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--store", &verify_store),
        ("--owned", &src),
        ("--readonly", &dep),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let Some(ov_hex) = get_str(&summary, "overlay") else {
        assert!(!every_edited, "{tag}: no image: {summary:?}");
        return (patch_text, Value::Null, summary, clang_fail);
    };
    let ov_id = Digest::from_hex(ov_hex).unwrap();
    wp343_publish_overlay(&migrate_store, &verify_store, &ov_id);
    let Some(Value::Array(units)) = get_field(&summary, "units") else { panic!("{tag}: units") };
    let ids: Vec<_> = units
        .iter()
        .filter(|unit| get_field(unit, "edited") == Some(&Value::Bool(true)))
        .map(|unit| get_str(unit, "observer").unwrap())
        .collect();
    if every_edited {
        assert_eq!(ids.len(), tus.len(), "{tag}: every TU is edited: {summary:?}");
    } else if ids.is_empty() {
        return (patch_text, Value::Null, summary, clang_fail);
    }
    let selection = root.join("verify-observers");
    fs::write(&selection, ids.join("\n")).unwrap();
    let mut args = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
    args.extend(["--plan".into(), plan.into(), "--overlay".into(), ov_id.to_string().into()]);
    for (flag, path) in [
        ("--store", verify_store.as_path()),
        ("--declared", &decl),
        ("--harness-selection", &selection),
        ("--report", &report),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
    (patch_text, json::parse(&fs::read(&report).unwrap()).unwrap(), summary, clang_fail)
}
