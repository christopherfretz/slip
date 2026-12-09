//! Review probes, WP-361 round 2: a main file's directive written from the root
//! (the only place it still is) when another unit includes that source file.
//! The spec says that contest is `pin none` and fails closed; slip's rules say
//! a refusal that pins nothing is never acceptable. These read what happens.
use super::*;

const DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace yaml { int stays_yaml(); }\n\
    namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";
const OWN_YAML: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\n\
    namespace yaml {\n\nint stays_yaml();\n\n}\n}\n";
const OWN_FS: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
    namespace sys { namespace fs { int moving_fs(); } }\n}\n";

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

fn show(tag: &str, patch: &str, report: &Value, summary: &Value) -> String {
    format!("{tag}\n--- summary\n{summary:?}\n--- report verdict {:?}\n--- patch\n{patch}", get_str(report, "verdict"))
}

/// Shape (a) in `a.cpp`'s own text, and `b.cpp` includes `a.cpp`. For `a.cpp`
/// the follower is in its main file (rooted); for `b.cpp` it is in a header
/// (kept, pair demoted). Expect: the plan completes, no pin_none, both images
/// compile (wp343_run_edited runs clang on each).
#[test]
fn zz_wp361_r2_main_file_follower_included_by_another_unit() {
    let a = "#include \"own.h\"\nusing namespace legacy;\nusing namespace yaml;\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n";
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_YAML),
        ("a.cpp", a),
        ("b.cpp", "#include \"a.cpp\"\nint user2() { return user() + stays_yaml(); }\n"),
    ];
    let (patch, report, summary, clang) = run_soft("r2-incl-a", &files, &["a.cpp", "b.cpp"], false);
    let shown = show("r2-incl-a", &patch, &report, &summary);
    let shown = format!("{shown}\n--- clang failures {clang:?}\n--- report {report:?}");
    eprintln!("{shown}");
    assert!(clang.is_empty() || get_str(&report, "verdict") != Some("verified"), "WRONG (verify accepts, clang rejects): {shown}");
    assert!(clang.is_empty(), "clang rejects a post-image: {shown}");
    assert_eq!(pin_none(&summary), 0, "PIN_NONE: {shown}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{shown}");
    assert!(patch.contains("namespace acme"), "nothing moved: {shown}");
}

/// Shape (b), a block directive in a function that stays, in `a.cpp`'s own text,
/// and `b.cpp` includes `a.cpp`.
#[test]
fn zz_wp361_r2_main_file_block_directive_included_by_another_unit() {
    let a = "#include \"own.h\"\nusing namespace legacy;\nusing namespace legacy::sys;\n\
             namespace legacy { int owned_fn() { return 1; } \
             namespace sys { namespace fs { int moving_fs() { return 3; } } } }\n\
             namespace { struct W { int f() { using namespace sys::fs; \
             return stays_fs() + moving_fs(); } }; }\n\
             int user() { return owned_fn() + dep_anchor() + stays_sys() + W().f(); }\n";
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_FS),
        ("a.cpp", a),
        ("b.cpp", "#include \"a.cpp\"\nint user2() { return user(); }\n"),
    ];
    let (patch, report, summary, clang) = run_soft("r2-incl-b", &files, &["a.cpp", "b.cpp"], false);
    let shown = show("r2-incl-b", &patch, &report, &summary);
    let shown = format!("{shown}\n--- clang failures {clang:?}\n--- report {report:?}");
    eprintln!("{shown}");
    assert!(clang.is_empty() || get_str(&report, "verdict") != Some("verified"), "WRONG (verify accepts, clang rejects): {shown}");
    assert!(clang.is_empty(), "clang rejects a post-image: {shown}");
    assert_eq!(pin_none(&summary), 0, "PIN_NONE: {shown}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{shown}");
    assert!(patch.contains("namespace acme"), "nothing moved: {shown}");
}

/// Control for the fallback: shape (a) in a header with ONE includer (nothing
/// can contest it). Round 1 rooted it and verify accepted; the main-file guard
/// now keeps the text and leaves the dropped nomination. Reads the verdict.
#[test]
fn zz_wp361_r2_header_follower_single_includer() {
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_YAML),
        ("uses.h", "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace yaml;\n"),
        (
            "a.cpp",
            "#include \"uses.h\"\nnamespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
        ),
    ];
    let (patch, report, summary, clang) = run_soft("r2-hdr-one", &files, &["a.cpp"], false);
    let shown = show("r2-hdr-one", &patch, &report, &summary);
    let shown = format!("{shown}\n--- clang failures {clang:?}\n--- report {report:?}");
    eprintln!("{shown}");
    assert!(clang.is_empty() || get_str(&report, "verdict") != Some("verified"), "WRONG (verify accepts, clang rejects): {shown}");
    assert!(clang.is_empty(), "clang rejects a post-image: {shown}");
    assert_eq!(pin_none(&summary), 0, "PIN_NONE: {shown}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{shown}");
}

/// `own.h` with `n` more movers `m0..` in `legacy`, and `c.cpp` defining them.
fn many(own: &str, n: usize) -> (String, String) {
    let mut own = String::from(own.strip_suffix("}\n").unwrap());
    let mut defs = String::from("#include \"own.h\"\nnamespace legacy {\n");
    for i in 0..n {
        writeln!(own, "int m{i}();").unwrap();
        writeln!(defs, "int m{i}() {{ return {i}; }}").unwrap();
    }
    own.push_str("}\n");
    defs.push_str("}\n");
    (own, defs)
}

/// The root directive in a shared header `uses.h`; `a.cpp` writes the follower
/// `using namespace yaml;` in its own text (main file: rooted, so `a.cpp` pairs
/// `uses.h`'s directive), `b.cpp` gets the same follower from a header `fol.h`
/// (not main file: kept, so `b.cpp` demotes `uses.h`'s pair). The two includers
/// disagree about the pair in `uses.h`. `c.cpp` defines twelve more movers.
/// Expect, as on main (where both demote): the plan completes and the rest of
/// `legacy` moves.
#[test]
fn zz_wp361_r2_shared_root_directive_followers_in_main_and_header() {
    let (own, defs) = many(OWN_YAML, 12);
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", own.as_str()),
        ("uses.h", "#pragma once\n#include \"own.h\"\nusing namespace legacy;\n"),
        ("fol.h", "#pragma once\nusing namespace yaml;\n"),
        (
            "a.cpp",
            "#include \"uses.h\"\nusing namespace yaml;\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
        ),
        ("b.cpp", "#include \"uses.h\"\n#include \"fol.h\"\nint user2() { return owned_fn() + stays_yaml(); }\n"),
        ("c.cpp", defs.as_str()),
    ];
    let (patch, report, summary, clang) =
        run_soft("r2-shared-root", &files, &["a.cpp", "b.cpp", "c.cpp"], false);
    let shown = show("r2-shared-root", &patch, &report, &summary);
    let shown = format!("{shown}\n--- clang failures {clang:?}\n--- report {report:?}");
    eprintln!("{shown}");
    assert!(clang.is_empty() || get_str(&report, "verdict") != Some("verified"), "WRONG (verify accepts, clang rejects): {shown}");
    assert!(clang.is_empty(), "clang rejects a post-image: {shown}");
    assert_eq!(pin_none(&summary), 0, "PIN_NONE: {shown}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{shown}");
    assert!(patch.contains("+namespace acme {\n int m0() {"), "rest did not move: {shown}");
}

/// The same with no extra movers (the minimal shape).
#[test]
fn zz_wp361_r2_shared_root_directive_followers_in_main_and_header_small() {
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_YAML),
        ("uses.h", "#pragma once\n#include \"own.h\"\nusing namespace legacy;\n"),
        ("fol.h", "#pragma once\nusing namespace yaml;\n"),
        (
            "a.cpp",
            "#include \"uses.h\"\nusing namespace yaml;\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
        ),
        ("b.cpp", "#include \"uses.h\"\n#include \"fol.h\"\nint user2() { return owned_fn() + stays_yaml(); }\n"),
    ];
    let (patch, report, summary, clang) =
        run_soft("r2-shared-root-small", &files, &["a.cpp", "b.cpp"], false);
    let shown = show("r2-shared-root-small", &patch, &report, &summary);
    let shown = format!("{shown}\n--- clang failures {clang:?}\n--- report {report:?}");
    eprintln!("{shown}");
    assert!(clang.is_empty() || get_str(&report, "verdict") != Some("verified"), "WRONG (verify accepts, clang rejects): {shown}");
    assert!(clang.is_empty(), "clang rejects a post-image: {shown}");
    assert_eq!(pin_none(&summary), 0, "PIN_NONE: {shown}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{shown}");
    assert!(patch.contains("namespace acme"), "nothing moved: {shown}");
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
