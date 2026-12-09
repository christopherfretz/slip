//! Review probes, WP-361 round 4: the fallen-directive refusal (a fallback
//! directive whose nominee the includer's image declares on no stayers' side).
//! Each probe runs WP-351's contested header target with a different `b.cpp`.
use super::*;

const DEP4: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";
const OWN4: &str = "#pragma once\nnamespace legacy {\nint owned_fn();\n\
    namespace sys { int moving_sys(); }\n}\n";
const DEFS4: &str = "namespace legacy { int owned_fn() { return 1; } namespace sys { int moving_sys() { return 2; } } }\n";

fn per_round(summary: &Value, key: &str) -> Vec<u64> {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { return vec![] };
    rounds.iter().map(|r| get_u64(r, key).unwrap_or(0)).collect()
}

fn pin_none4(summary: &Value) -> u64 {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { return 0 };
    rounds
        .iter()
        .map(|r| match get_field(r, "pin_none_by_reason") {
            Some(Value::Object(m)) => m
                .iter()
                .map(
                    |(_, v)| if let Value::Int(n) = v { u64::try_from(*n).unwrap_or(0) } else { 0 },
                )
                .sum(),
            _ => 0,
        })
        .sum()
}

/// Runs the fixture with `b`, prints the outcome, and asserts what main gives
/// for the original fixture: plan complete refusal-free, no `pin none`, Clang
/// accepts every post-image, and verify never accepts an image Clang rejects.
fn run4(tag: &str, b: &str) -> (String, Value) {
    run4_with(tag, b, &[])
}

fn run4_with(tag: &str, b: &str, extra: &[&str]) -> (String, Value) {
    let a = format!(
        "#include \"dep/keep.h\"\n#include \"own.h\"\n#include \"uses.h\"\n{DEFS4}\
         int user() {{ return owned_fn() + stays_sys() + moving_sys(); }}\n"
    );
    let files = [
        ("dep/keep.h", DEP4),
        ("own.h", OWN4),
        ("uses.h", "#pragma once\nusing namespace legacy;\nusing namespace sys;\n"),
        ("a.cpp", a.as_str()),
        ("b.cpp", b),
    ];
    let (patch, report, summary, clang) =
        run_soft_with(tag, &files, &["a.cpp", "b.cpp"], false, extra);
    let rounds = get_field(&summary, "rounds");
    let shown = format!(
        "{tag}\n=== OUTCOME stop={:?} plan={:?} fallback_added={:?} pins_added={:?} pin_none={} clang_fail={} verify={:?}\n\
         --- rounds {rounds:?}\n--- clang {clang:?}\n--- report {report:?}\n--- patch\n{patch}",
        get_str(&summary, "stop_reason"),
        get_str(&summary, "plan_state"),
        per_round(&summary, "fallback_added"),
        per_round(&summary, "pins_added"),
        pin_none4(&summary),
        clang.len(),
        get_str(&report, "verdict"),
    );
    eprintln!("{shown}");
    assert!(
        clang.is_empty() || get_str(&report, "verdict") != Some("verified"),
        "WRONG (verify accepts, clang rejects): {shown}"
    );
    assert_eq!(pin_none4(&summary), 0, "PIN_NONE: {shown}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{shown}");
    assert!(clang.is_empty(), "clang rejects a post-image: {shown}");
    (patch, summary)
}

/// `b.cpp` uses only the outer directive's mover `owned_fn`.
#[test]
fn zz_wp361_r4_b_uses_outer_only() {
    run4(
        "r4-outer",
        "#include \"own.h\"\n#include \"uses.h\"\nint user2() { return owned_fn(); }\n",
    );
}

/// `b.cpp` uses movers through both directives.
#[test]
fn zz_wp361_r4_b_uses_both() {
    run4(
        "r4-both",
        "#include \"own.h\"\n#include \"uses.h\"\nint user2() { return owned_fn() + moving_sys(); }\n",
    );
}

/// WP-351's contested header target as is, under `--max-rounds 2`. On main it
/// completes in 2 rounds (round 1 pins `moving_sys`). The spec says a round that
/// grows the fallback set does not count toward the limit, so the head's two
/// growth rounds plus its two counted rounds (the pin, then the complete one)
/// must fit: the run completes in 4 rounds.
#[test]
fn zz_wp361_r4_growth_rounds_do_not_count_toward_the_limit() {
    let (_, summary) = run4_with(
        "r4-limit",
        "#include \"own.h\"\n#include \"uses.h\"\nint user2() { return moving_sys(); }\n",
        &["--max-rounds", "2"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let grown = per_round(&summary, "fallback_added").iter().filter(|&&n| n > 0).count() as u64;
    assert!(get_u64(&summary, "rounds_run").unwrap() <= 2 + grown, "{summary:?}");
}

/// `b.cpp` uses nothing through either directive.
#[test]
fn zz_wp361_r4_b_uses_nothing() {
    run4("r4-none", "#include \"own.h\"\n#include \"uses.h\"\nint user2() { return 0; }\n");
}

/// `b.cpp` sees the stayers' openings only AFTER the directives (the read-only
/// header is included after `uses.h`): the image test counts openings anywhere
/// in the unit.
#[test]
fn zz_wp361_r4_b_stayers_after_the_directives() {
    run4(
        "r4-late-stayers",
        "#include \"own.h\"\n#include \"uses.h\"\n#include \"dep/keep.h\"\nint user2() { return moving_sys(); }\n",
    );
}

/// The same with a stayers' use after the read-only header.
#[test]
fn zz_wp361_r4_b_stayers_after_the_directives_used() {
    run4(
        "r4-late-stayers-used",
        "#include \"own.h\"\n#include \"uses.h\"\n#include \"dep/keep.h\"\n\
         int user2() { return moving_sys() + stays_sys(); }\n",
    );
}

/// A copy of `wp343_run_edited` that records Clang failures instead of
/// panicking, so verify still runs and its verdict can be read.
#[allow(clippy::too_many_lines)]
fn run_soft_with(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    every_edited: bool,
    extra: &[&str],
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
    args.extend(os(extra));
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
