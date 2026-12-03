//! End-to-end CLI integration tests for `slip migrate survey` (`spec/migrate.md` §10, WP-192).
//!
//! Verifies:
//! - Round-0 execution writes `<store>/basis.0` (`BASI` v1) and `<store>/census.json` (`slip.census.v1`).
//! - Round-0 shard carries section 40 (`facts`) and `m4.s0.fact_bytes` + `m4.s0.directive_table_passes == 1`.
//! - Re-running `slip migrate survey` on the same store with a modified `--policy` reuses round-0 shards
//!   without re-parsing (same shard mtimes and same `FactBlob` digests) while updating `basis.0`.
//! - Both policy errors of `09` §3.1 exit 3 with exact stderr messages.
//! - Both `--format text` and `--format json` (`slip.survey.v1`) are valid and deterministic.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use slip_exec::store::{Access, Store};
use slip_model::json;
use slip_model::migrate::{BasisRoot, BlockDisposition, BlockRefusalKind, FileBasisPart};
use slip_model::{Phase, Plan, Shard};
use slip_reduce::survey::{CENSUS_JSON_FORMAT, SURVEY_JSON_FORMAT};

fn test_root(name: &str) -> PathBuf {
    let base = std::env::var_os("SLIP_TEST_ROOT").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = base.join(format!("slip-cli-wp192-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    slip_spelling::real_path(&dir).unwrap()
}

fn slip_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_slip"))
}

fn write_cdb(dir: &Path, files: &[&str]) -> PathBuf {
    let dir_s = dir.to_string_lossy();
    let mut entries = Vec::new();
    for f in files {
        let abs = format!("{dir_s}/{f}");
        entries.push(format!(
            "  {{\"directory\": \"{dir_s}\", \"file\": \"{abs}\", \"arguments\": [\"c++\", \"-std=c++20\", \"-I{dir_s}\", \"-c\", \"{abs}\"]}}"
        ));
    }
    let db = dir.join("compile_commands.json");
    fs::write(&db, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
    db
}

fn run_slip(args: &[OsString]) -> (i32, String, String) {
    let out = Command::new(slip_bin()).args(args).output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn cli_survey_end_to_end_artifacts_counters_json_and_policy_reuse() {
    let root = test_root("e2e");
    let src = root.join("src");
    let dep = root.join("dep");
    let store_dir = root.join("store");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dep).unwrap();

    fs::write(
        src.join("api.h"),
        "#pragma once\nnamespace legacy {\nint move_me();\nint pin_me();\n}\n",
    )
    .unwrap();
    fs::write(
        dep.join("ro.h"),
        "#pragma once\ninline int ro_user() { return legacy::move_me(); }\n",
    )
    .unwrap();
    fs::write(
        src.join("a.cpp"),
        r#"
#include "src/api.h"
namespace legacy {
int move_me() { return 1; }
int pin_me() { return 2; }
namespace sub1 { int s1 = 1; }
namespace sub2 { int s2 = 2; }
}
#include "dep/ro.h"
using namespace legacy;
using namespace legacy::sub1;
int use_all() {
    using namespace legacy::sub2;
    return move_me() + pin_me() + s1 + s2 + ro_user();
}
"#,
    )
    .unwrap();
    fs::write(src.join("unread.h"), "namespace legacy { int nobody_includes(); }\n").unwrap();

    let db = write_cdb(&root, &["src/a.cpp"]);

    // Run 1: text format, no policy.
    let args1: Vec<OsString> = vec![
        "migrate".into(),
        "survey".into(),
        "--db".into(),
        db.clone().into(),
        "--owned".into(),
        src.clone().into(),
        "--readonly".into(),
        dep.clone().into(),
        "--from".into(),
        "legacy".into(),
        "--to".into(),
        "acme".into(),
        "--store".into(),
        store_dir.clone().into(),
        "--relative-to".into(),
        root.clone().into(),
        "-j".into(),
        "1".into(),
    ];
    let (code1, stdout1, stderr1) = run_slip(&args1);
    assert_eq!(code1, 0, "stderr:\n{stderr1}\nstdout:\n{stdout1}");
    assert!(stdout1.contains("## 1. closure"), "{stdout1}");
    assert!(stdout1.contains("dep/ro.h:2:"), "{stdout1}");
    assert!(stdout1.contains("src/unread.h"), "{stdout1}");
    assert!(stdout1.contains("## 12. estimate"), "{stdout1}");

    // Verify `<store>/basis.0` and `<store>/census.json`.
    let basis1_bytes = fs::read(store_dir.join("basis.0")).expect("basis.0 written");
    let basis1 = BasisRoot::from_bytes(&basis1_bytes).expect("valid BASI v1");
    let census_bytes = fs::read(store_dir.join("census.json")).expect("census.json written");
    let census_val = json::parse(&census_bytes).expect("valid census JSON");
    assert_eq!(census_val.get("format").and_then(json::Value::as_str), Some(CENSUS_JSON_FORMAT));
    assert_eq!(census_val.get("clean").and_then(json::Value::as_bool), Some(true));

    // Inspect round-0 shard in store: verify section 40 + `m4.s0.*` counters!
    let (shard_path, shard_mtime_1) = assert_round0_shard_counters(&store_dir);

    // Run 2: same store, JSON format, with a `--policy` file pinning `legacy::pin_me()`.
    // Must reuse round-0 shard (mtime unchanged!) while producing a DIFFERENT `basis.0`.
    let policy_file = root.join("policy.txt");
    fs::write(&policy_file, "stay legacy::pin_me()\n").unwrap();
    let mut args2 = args1.clone();
    args2.push("--policy".into());
    args2.push(policy_file.clone().into());
    args2.push("--format".into());
    args2.push("json".into());

    let (code2, stdout2, stderr2) = run_slip(&args2);
    assert_eq!(code2, 0, "stderr:\n{stderr2}\nstdout:\n{stdout2}");
    let val = json::parse(stdout2.as_bytes()).expect("valid survey JSON");
    assert_eq!(val.get("format").and_then(json::Value::as_str), Some(SURVEY_JSON_FORMAT));

    let shard_mtime_2 = fs::metadata(&shard_path).unwrap().modified().unwrap();
    assert_eq!(shard_mtime_1, shard_mtime_2, "policy-only re-run must reuse round-0 shard");

    let basis2_bytes = fs::read(store_dir.join("basis.0")).unwrap();
    let basis2 = BasisRoot::from_bytes(&basis2_bytes).unwrap();
    assert_ne!(basis1.stay_set, basis2.stay_set, "policy must change stay_set in basis.0");
    assert_production_folds_unwired(&store_dir, &basis1, &basis2);

    assert_policy_errors(&root, &args1);
    let _ = fs::remove_dir_all(&root);
}

/// WP-252 (design 195-Ka §2.2, rule H-F): production folds `Wraps::Unwired`. Run 2 stays
/// `legacy::pin_me()`, so `a.cpp`'s root opening is `Mixed`: it refuses `stay_not_honoured`
/// pinning its subtree movers, and holds no run. Run 1 (no policy) has nothing to refuse.
/// Kills "a production call site passes `Wired`" (it would write a run, no refusal).
fn assert_production_folds_unwired(store_dir: &Path, basis1: &BasisRoot, basis2: &BasisRoot) {
    let store = Store::open(store_dir, Access::Shared).unwrap();
    let root_of = |basis: &BasisRoot| {
        let part_ref = basis
            .files
            .iter()
            .find(|f| f.file.ends_with(b"/src/a.cpp"))
            .expect("a basis part for src/a.cpp");
        let bytes = store.read_blob(&part_ref.part).unwrap().expect("part blob");
        let part = FileBasisPart::from_bytes(&bytes).unwrap();
        part.blocks.iter().min_by_key(|b| b.open_offset).cloned().expect("a block")
    };
    let b1 = root_of(basis1);
    assert_eq!(b1.disposition, BlockDisposition::AllMovers, "{b1:?}");
    assert!(b1.refusals.is_empty(), "{b1:?}");
    let b2 = root_of(basis2);
    assert_eq!(b2.disposition, BlockDisposition::Mixed, "{b2:?}");
    assert!(b2.runs.is_empty(), "Unwired writes no run: {b2:?}");
    assert!(
        b2.refusals.iter().any(|r| r.kind == BlockRefusalKind::StayNotHonoured
            && (r.lo, r.hi) == (b2.open_offset, b2.close_offset)
            && !r.pins.is_empty()),
        "{b2:?}"
    );
}

fn assert_round0_shard_counters(store_dir: &Path) -> (PathBuf, std::time::SystemTime) {
    let store = Store::open(store_dir, Access::Shared).unwrap();
    let plan_ids = store.find_plan("").unwrap();
    assert_eq!(plan_ids.len(), 1);
    let plan_bytes = store.read_plan(&plan_ids[0]).unwrap().unwrap();
    let plan = Plan::from_bytes(&plan_bytes).unwrap();
    assert_eq!(plan.observers.len(), 1);
    let obs_id = plan.observers[0].id;
    let shard_path = store.shard_path(&plan_ids[0], Phase::Map, 0, &obs_id);
    let shard_mtime_1 = fs::metadata(&shard_path).unwrap().modified().unwrap();
    let shard_bytes_1 = store.read_shard(&plan_ids[0], Phase::Map, 0, &obs_id).unwrap().unwrap();
    let shard1 = Shard::from_bytes(&shard_bytes_1).unwrap();
    assert!(shard1.facts.is_some());
    assert_eq!(
        shard1.counters.iter().find(|c| c.name == "m4.s0.directive_table_passes").map(|c| c.value),
        Some(1),
        "directive_table_passes must be 1 regardless of 3 directives: {:?}",
        shard1.counters
    );
    assert!(
        shard1.counters.iter().find(|c| c.name == "m4.s0.fact_bytes").is_some_and(|c| c.value > 0),
        "m4.s0.fact_bytes must be > 0"
    );
    (shard_path, shard_mtime_1)
}

fn assert_policy_errors(root: &Path, base_args: &[OsString]) {
    // Policy error 1: unknown entry -> exit 3, exact message.
    let bad_policy = root.join("bad_policy.txt");
    fs::write(&bad_policy, "stay-namespace legacy::sub1\n").unwrap();
    let mut args3 = base_args.to_vec();
    args3.push("--policy".into());
    args3.push(bad_policy.into());
    let (code3, _, stderr3) = run_slip(&args3);
    assert_eq!(code3, 3, "stderr:\n{stderr3}");
    assert!(
        stderr3.contains("slip: policy: stay-namespace legacy::sub1: unknown entry"),
        "stderr:\n{stderr3}"
    );

    // Policy error 2: entry names nothing -> exit 3, exact message.
    let missing_policy = root.join("missing_policy.txt");
    fs::write(&missing_policy, "stay legacy::no_such_entity()\n").unwrap();
    let mut args4 = base_args.to_vec();
    args4.push("--policy".into());
    args4.push(missing_policy.into());
    let (code4, _, stderr4) = run_slip(&args4);
    assert_eq!(code4, 3, "stderr:\n{stderr4}");
    assert!(
        stderr4.contains("slip: policy: stay legacy::no_such_entity() names no entity"),
        "stderr:\n{stderr4}"
    );
}

// ===========================================================================
// WP-254 (195-Ka A3, OWN-G): CLI end-to-end tests, slip verify & guard RB
// ===========================================================================

fn clang_syntax_only(root: &Path, tu: &Path) {
    let out = Command::new("clang++-19")
        .arg("-std=c++20")
        .arg("-fsyntax-only")
        .arg(format!("-I{}", root.display()))
        .arg(tu)
        .output()
        .expect("run clang++-19");
    assert!(
        out.status.success(),
        "clang++-19 rejected {}:\n{}",
        tu.display(),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn read_basis_kept(store_dir: &Path) -> Vec<slip_model::Digest> {
    let basis_bytes = fs::read(store_dir.join("basis.0")).expect("read basis.0");
    let basis = BasisRoot::from_bytes(&basis_bytes).expect("parse basis.0");
    let store = Store::open(store_dir, Access::Shared).expect("open store");
    let part_bytes =
        store.read_blob(&basis.stay_set).expect("read stay_set blob").expect("stay_set exists");
    let stay =
        slip_model::migrate::StaySetPart::from_bytes(&part_bytes).expect("parse StaySetPart");
    stay.kept
}

fn run_parse_declare_verify(
    root: &Path,
    db: &Path,
    pre: &Path,
    post: &Path,
    owned_dir: &Path,
    rebuilt_dir: &Path,
    decl_txt: &str,
) -> (String, String, String) {
    let verify_store = root.join("verify-store");
    let decl_file = root.join("declared.txt");
    fs::write(&decl_file, decl_txt).unwrap();

    let (parse_code, parse_out, parse_err) = run_slip(&[
        "parse".into(),
        "--db".into(),
        db.into(),
        "--owned".into(),
        owned_dir.into(),
        "--rebuilt".into(),
        rebuilt_dir.into(),
        "--store".into(),
        verify_store.clone().into(),
    ]);
    assert_eq!(parse_code, 0, "slip parse failed:\nstdout:\n{parse_out}\nstderr:\n{parse_err}");
    let plan_id = parse_out.lines().next().unwrap().split_whitespace().last().unwrap().to_owned();

    let decl_bin = root.join("declared.bin");
    let (dc, dout, derr) = run_slip(&[
        "declare".into(),
        "--plan".into(),
        plan_id.clone().into(),
        "--from".into(),
        decl_file.into(),
        "--out".into(),
        decl_bin.clone().into(),
        "--owned".into(),
        owned_dir.into(),
        "--rebuilt".into(),
        rebuilt_dir.into(),
        "--store".into(),
        verify_store.clone().into(),
    ]);
    assert_eq!(dc, 0, "slip declare failed:\nstdout:\n{dout}\nstderr:\n{derr}");

    let report_json = root.join("verify-report.json");
    let (vc, vout, verr) = run_slip(&[
        "verify".into(),
        "--plan".into(),
        plan_id.into(),
        "--declared".into(),
        decl_bin.into(),
        "--root".into(),
        pre.into(),
        "--post".into(),
        post.into(),
        "--report".into(),
        report_json.clone().into(),
        "--store".into(),
        verify_store.into(),
    ]);
    assert_eq!(vc, 0, "slip verify failed:\nstdout:\n{vout}\nstderr:\n{verr}");
    let vjson = fs::read_to_string(&report_json).expect("read verify report JSON");
    (vjson, vout, verr)
}

/// Design 195-Ka §11 A3: unlisted file declaring under `--from` (including one sitting right
/// inside the `compile_commands.json` database directory!) exits 3 naming the file.
#[test]
fn own_g_unlisted_file_declaring_under_root_is_input_error() {
    let root = test_root("own-g-unlisted-err");
    let src = root.join("src");
    let db_dir = root.join("build");
    let store_dir = root.join("store");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&db_dir).unwrap();

    // Put the unlisted declaring header directly inside the compilation database's directory
    // (`build/abi-breaking.h` alongside `build/compile_commands.json`) to kill the mutant
    // "the check skips files under the database's directory".
    let gen_h = db_dir.join("abi-breaking.h");
    fs::write(&gen_h, "namespace legacy { extern int DisableABIBreakingChecks; }\n").unwrap();
    let tu = src.join("ABIBreak.cpp");
    fs::write(
        &tu,
        "#include \"build/abi-breaking.h\"\nnamespace legacy { int DisableABIBreakingChecks = 0; }\n",
    )
    .unwrap();

    let db = db_dir.join("compile_commands.json");
    fs::write(
        &db,
        format!(
            "[\n  {{\"directory\": \"{}\", \"file\": \"{}\", \"arguments\": [\"c++\", \"-std=c++20\", \"-I{}\", \"-c\", \"{}\"]}}\n]\n",
            db_dir.display(),
            tu.display(),
            root.display(),
            tu.display(),
        ),
    )
    .unwrap();

    let args: Vec<OsString> = vec![
        "migrate".into(),
        "survey".into(),
        "--db".into(),
        db.into(),
        "--from".into(),
        "legacy".into(),
        "--to".into(),
        "acme".into(),
        "--owned".into(),
        src.into(),
        "--store".into(),
        store_dir.into(),
    ];
    let (code, stdout, stderr) = run_slip(&args);
    assert_eq!(code, 3, "expected input error exit 3\nstdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(
        stderr.contains(&gen_h.to_string_lossy().into_owned()),
        "stderr must name the unlisted file {}:\n{stderr}",
        gen_h.display()
    );
    assert!(stderr.contains("--unlisted-readonly"), "stderr:\n{stderr}");
    let _ = fs::remove_dir_all(&root);
}

/// Design 195-Ka §11 A3: `--unlisted-readonly` restores the old default, exits 0, lists the
/// file in section 6 and JSON `unlisted_root_files`, and makes its entities S1 stayers.
#[test]
fn own_g_unlisted_readonly_flag_restores() {
    let root = test_root("own-g-unlisted-ro");
    let src = root.join("src");
    let build = root.join("build");
    let store_dir = root.join("store");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&build).unwrap();

    fs::write(
        build.join("abi-breaking.h"),
        "namespace legacy { extern int DisableABIBreakingChecks; }\n",
    )
    .unwrap();
    fs::write(
        src.join("ABIBreak.cpp"),
        "#include \"build/abi-breaking.h\"\nnamespace legacy { int DisableABIBreakingChecks = 0; }\n",
    )
    .unwrap();
    let db = write_cdb(&root, &["src/ABIBreak.cpp"]);

    let base_args: Vec<OsString> = vec![
        "migrate".into(),
        "survey".into(),
        "--db".into(),
        db.into(),
        "--from".into(),
        "legacy".into(),
        "--to".into(),
        "acme".into(),
        "--owned".into(),
        src.into(),
        "--unlisted-readonly".into(),
        "--store".into(),
        store_dir.into(),
        "--relative-to".into(),
        root.clone().into(),
    ];
    let (code_txt, stdout_txt, stderr_txt) = run_slip(&base_args);
    assert_eq!(code_txt, 0, "stderr:\n{stderr_txt}\nstdout:\n{stdout_txt}");
    assert!(stdout_txt.contains("S1 dependency: 1"), "{stdout_txt}");
    assert!(stdout_txt.contains("S1g generated: 0"), "{stdout_txt}");
    assert!(stdout_txt.contains("unlisted files declaring under legacy: 1"), "{stdout_txt}");
    assert!(stdout_txt.contains("build/abi-breaking.h"), "{stdout_txt}");

    let mut json_args = base_args;
    json_args.push("--format".into());
    json_args.push("json".into());
    let (code_j, stdout_j, stderr_j) = run_slip(&json_args);
    assert_eq!(code_j, 0, "stderr:\n{stderr_j}");
    let val = json::parse(stdout_j.as_bytes()).expect("valid JSON");
    let ul = val.get("unlisted_root_files").and_then(json::Value::as_array).unwrap();
    assert_eq!(ul.len(), 1);
    assert_eq!(ul[0].as_str(), Some("build/abi-breaking.h"));
    assert_eq!(
        val.get("stay_set").and_then(|s| s.get("s1_dependency")).and_then(json::Value::as_u64),
        Some(1)
    );
    assert_eq!(
        val.get("stay_set").and_then(|s| s.get("s1g_generated")).and_then(json::Value::as_u64),
        Some(0)
    );
    let _ = fs::remove_dir_all(&root);
}

/// Design 195-Ka §11 A3: a file listed via `--readonly` declaring under `--from` exits 0 with
/// `unlisted_root_files` empty and S1 dependency stay reasons (not S1g).
#[test]
fn own_g_listed_readonly_is_s1() {
    let root = test_root("own-g-listed-ro");
    let src = root.join("src");
    let dep = root.join("dep");
    let store_dir = root.join("store");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dep).unwrap();

    fs::write(dep.join("third.h"), "namespace legacy { extern int ThirdParty; }\n").unwrap();
    fs::write(
        src.join("a.cpp"),
        "#include \"dep/third.h\"\nint f() { return legacy::ThirdParty; }\n",
    )
    .unwrap();
    let db = write_cdb(&root, &["src/a.cpp"]);

    let args: Vec<OsString> = vec![
        "migrate".into(),
        "survey".into(),
        "--db".into(),
        db.into(),
        "--from".into(),
        "legacy".into(),
        "--to".into(),
        "acme".into(),
        "--owned".into(),
        src.into(),
        "--readonly".into(),
        dep.into(),
        "--store".into(),
        store_dir.into(),
        "--format".into(),
        "json".into(),
    ];
    let (code, stdout, stderr) = run_slip(&args);
    assert_eq!(code, 0, "stderr:\n{stderr}");
    let val = json::parse(stdout.as_bytes()).expect("valid JSON");
    assert_eq!(val.get("unlisted_root_files").and_then(json::Value::as_array).unwrap().len(), 0);
    assert_eq!(
        val.get("stay_set").and_then(|s| s.get("s1_dependency")).and_then(json::Value::as_u64),
        Some(1)
    );
    assert_eq!(
        val.get("stay_set").and_then(|s| s.get("s1g_generated")).and_then(json::Value::as_u64),
        Some(0)
    );
    let _ = fs::remove_dir_all(&root);
}

/// Design 195-Ka §11 A3: the `abi-breaking.h` shape end-to-end through `slip migrate survey`,
/// `clang++-19`, and `slip verify`: S1 == 0, S1g == 2, post-image unchanged, `slip verify`
/// accepts with `verdict == "verified"`, and guard RB stays completely quiet (`left == 0`).
#[test]
fn own_g_rebuilt_opening_units_stay_s1g() {
    let root = test_root("own-g-s1g-verify");
    let pre = root.join("pre");
    let post = root.join("post");
    let store_dir = root.join("survey-store");

    let abi_src = "namespace legacy {\n\
extern int DisableABIBreakingChecks;\n\
__attribute__((visibility(\"hidden\"))) inline int *VerifyDisableABIBreakingChecks = &DisableABIBreakingChecks;\n\
}\n";
    let cpp_src = "#include \"build/abi-breaking.h\"\n\
namespace legacy {\n\
int DisableABIBreakingChecks = 0;\n\
}\n";

    for tree in [&pre, &post] {
        fs::create_dir_all(tree.join("src")).unwrap();
        fs::create_dir_all(tree.join("build")).unwrap();
        fs::write(tree.join("build/abi-breaking.h"), abi_src).unwrap();
        fs::write(tree.join("src/ABIBreak.cpp"), cpp_src).unwrap();
    }

    clang_syntax_only(&pre, &pre.join("src/ABIBreak.cpp"));
    clang_syntax_only(&post, &post.join("src/ABIBreak.cpp"));

    let db = write_cdb(&pre, &["src/ABIBreak.cpp"]);
    let survey_args: Vec<OsString> = vec![
        "migrate".into(),
        "survey".into(),
        "--db".into(),
        db.clone().into(),
        "--from".into(),
        "legacy".into(),
        "--to".into(),
        "acme".into(),
        "--owned".into(),
        pre.join("src").into(),
        "--rebuilt".into(),
        pre.join("build").into(),
        "--store".into(),
        store_dir.clone().into(),
        "--relative-to".into(),
        pre.clone().into(),
    ];
    let (code_t, out_t, err_t) = run_slip(&survey_args);
    assert_eq!(code_t, 0, "stderr:\n{err_t}\nstdout:\n{out_t}");
    assert!(out_t.contains("S1 dependency: 0"), "{out_t}");
    assert!(out_t.contains("S1g generated: 2"), "{out_t}");
    assert!(out_t.contains("held until derived edits (S1g): 2"), "{out_t}");
    assert!(out_t.contains("legacy::DisableABIBreakingChecks"), "{out_t}");
    assert!(out_t.contains("legacy::VerifyDisableABIBreakingChecks"), "{out_t}");
    assert!(!out_t.contains("unlisted files declaring under"), "{out_t}");

    let mut json_args = survey_args;
    json_args.push("--format".into());
    json_args.push("json".into());
    let (code_j, out_j, err_j) = run_slip(&json_args);
    assert_eq!(code_j, 0, "stderr:\n{err_j}");
    let val = json::parse(out_j.as_bytes()).expect("valid JSON");
    assert_eq!(
        val.get("stay_set").and_then(|s| s.get("s1_dependency")).and_then(json::Value::as_u64),
        Some(0)
    );
    assert_eq!(
        val.get("stay_set").and_then(|s| s.get("s1g_generated")).and_then(json::Value::as_u64),
        Some(2)
    );
    assert_eq!(val.get("generated_held").and_then(json::Value::as_array).unwrap().len(), 2);
    assert_eq!(val.get("unlisted_root_files").and_then(json::Value::as_array).unwrap().len(), 0);

    // Build `declared.txt` from `basis.0`'s `StaySetPart.kept` and run `slip parse` + `declare` + `verify`.
    let kept = read_basis_kept(&store_dir);
    assert_eq!(kept.len(), 2, "both S1g units must be exported in StaySetPart.kept");
    let mut decl_txt = String::from("relocate legacy => :: acme\n");
    for k in &kept {
        use std::fmt::Write as _;
        writeln!(&mut decl_txt, "stayer @{k}").unwrap();
    }
    let (vjson, vout, verr) = run_parse_declare_verify(
        &root,
        &db,
        &pre,
        &post,
        &pre.join("src"),
        &pre.join("build"),
        &decl_txt,
    );
    let vj = json::parse(vjson.as_bytes()).expect("verify JSON");
    assert_eq!(vj.get("verdict").and_then(json::Value::as_str), Some("verified"), "{vjson}");
    let declares = vj
        .get("rebuilt")
        .and_then(|r| r.get("declares"))
        .and_then(json::Value::as_array)
        .expect("rebuilt.declares array");
    assert_eq!(declares.len(), 1, "{vjson}");
    assert_eq!(declares[0].get("left").and_then(json::Value::as_u64), Some(0), "{vjson}");
    assert_eq!(declares[0].get("left_kept").and_then(json::Value::as_u64), Some(3), "{vjson}");
    assert!(!vout.contains("still declares"), "guard RB must stay quiet:\n{vout}");
    assert!(!verr.contains("still declares"), "guard RB must stay quiet:\n{verr}");
    let _ = fs::remove_dir_all(&root);
}

/// Design 195-Ka §11 A3: a rebuilt fragment included inside an owned block moves with the block;
/// `clang++-19` and `slip verify` both accept the moved post-image with `--rebuilt gen`.
#[test]
fn own_g_rebuilt_fragment_in_owned_block_moves() {
    let root = test_root("own-g-frag-verify");
    let pre = root.join("pre");
    let post = root.join("post");
    let store_dir = root.join("survey-store");

    let frag_src = "inline int frag_val() { return 42; }\n";
    let pre_cpp = "namespace legacy {\n#include \"gen/frag.inc\"\n}\nint main() { return legacy::frag_val(); }\n";
    let post_cpp =
        "namespace acme {\n#include \"gen/frag.inc\"\n}\nint main() { return acme::frag_val(); }\n";

    fs::create_dir_all(pre.join("src")).unwrap();
    fs::create_dir_all(pre.join("gen")).unwrap();
    fs::write(pre.join("gen/frag.inc"), frag_src).unwrap();
    fs::write(pre.join("src/a.cpp"), pre_cpp).unwrap();

    fs::create_dir_all(post.join("src")).unwrap();
    fs::create_dir_all(post.join("gen")).unwrap();
    fs::write(post.join("gen/frag.inc"), frag_src).unwrap();
    fs::write(post.join("src/a.cpp"), post_cpp).unwrap();

    clang_syntax_only(&pre, &pre.join("src/a.cpp"));
    clang_syntax_only(&post, &post.join("src/a.cpp"));

    let db = write_cdb(&pre, &["src/a.cpp"]);
    let (sc, sout, serr) = run_slip(&[
        "migrate".into(),
        "survey".into(),
        "--db".into(),
        db.clone().into(),
        "--from".into(),
        "legacy".into(),
        "--to".into(),
        "acme".into(),
        "--owned".into(),
        pre.join("src").into(),
        "--rebuilt".into(),
        pre.join("gen").into(),
        "--store".into(),
        store_dir.into(),
        "--format".into(),
        "json".into(),
    ]);
    assert_eq!(sc, 0, "stderr:\n{serr}");
    let val = json::parse(sout.as_bytes()).expect("valid JSON");
    assert_eq!(
        val.get("stay_set").and_then(|s| s.get("s1_dependency")).and_then(json::Value::as_u64),
        Some(0)
    );
    assert_eq!(
        val.get("stay_set").and_then(|s| s.get("s1g_generated")).and_then(json::Value::as_u64),
        Some(0)
    );
    assert_eq!(val.get("generated_held").and_then(json::Value::as_array).unwrap().len(), 0);

    let (vjson, _, _) = run_parse_declare_verify(
        &root,
        &db,
        &pre,
        &post,
        &pre.join("src"),
        &pre.join("gen"),
        "relocate legacy => :: acme\n",
    );
    let vj = json::parse(vjson.as_bytes()).expect("verify JSON");
    assert_eq!(vj.get("verdict").and_then(json::Value::as_str), Some("verified"), "{vjson}");
    let _ = fs::remove_dir_all(&root);
}

/// Design 195-Ka §11 A3 + symlink canonicalization probe: `--owned src --rebuilt build
/// --readonly <symlink-to-build/_deps>` resolves canonical paths cleanly and longest entry wins.
#[test]
fn own_g_longest_entry_readonly_inside_rebuilt() {
    let root = test_root("own-g-longest-cli");
    let src = root.join("src");
    let build = root.join("build");
    let deps = build.join("_deps");
    let deps_link = root.join("deps_link");
    let store_dir = root.join("store");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&deps).unwrap();
    std::os::unix::fs::symlink(&deps, &deps_link).unwrap();

    fs::write(build.join("gen.h"), "namespace legacy { extern int GenVal; }\n").unwrap();
    fs::write(deps.join("third.h"), "namespace legacy { extern int DepVal; }\n").unwrap();
    fs::write(
        src.join("a.cpp"),
        "#include \"build/gen.h\"\n#include \"build/_deps/third.h\"\nint f() { return legacy::GenVal + legacy::DepVal; }\n",
    )
    .unwrap();
    let db = write_cdb(&root, &["src/a.cpp"]);

    let (code, stdout, stderr) = run_slip(&[
        "migrate".into(),
        "survey".into(),
        "--db".into(),
        db.into(),
        "--from".into(),
        "legacy".into(),
        "--to".into(),
        "acme".into(),
        "--owned".into(),
        src.into(),
        "--rebuilt".into(),
        build.into(),
        "--readonly".into(),
        deps_link.into(),
        "--store".into(),
        store_dir.into(),
        "--format".into(),
        "json".into(),
    ]);
    assert_eq!(code, 0, "stderr:\n{stderr}");
    let val = json::parse(stdout.as_bytes()).expect("valid JSON");
    assert_eq!(val.get("unlisted_root_files").and_then(json::Value::as_array).unwrap().len(), 0);
    assert_eq!(
        val.get("stay_set").and_then(|s| s.get("s1_dependency")).and_then(json::Value::as_u64),
        Some(1)
    );
    assert_eq!(
        val.get("stay_set").and_then(|s| s.get("s1g_generated")).and_then(json::Value::as_u64),
        Some(1)
    );
    assert_eq!(val.get("generated_held").and_then(json::Value::as_array).unwrap().len(), 1);
    let _ = fs::remove_dir_all(&root);
}

/// A seeded `survey-store` for the round-0 reuse tests (WP-254 FR1 WA1, design 254r
/// §7.4): one rebuilt header with two `legacy` entities (S1g on a fresh map), the
/// arguments, the store, its `survey.<plan>.meta` and the meta the seed run wrote.
struct SeededStore {
    root: PathBuf,
    args: Vec<OsString>,
    store_dir: PathBuf,
    meta_path: PathBuf,
    orig_meta: String,
}

impl SeededStore {
    fn new(tag: &str) -> SeededStore {
        let root = test_root(tag);
        let src = root.join("src");
        let build = root.join("build");
        let store_dir = root.join("survey-store");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&build).unwrap();

        fs::write(
            build.join("abi-breaking.h"),
            "namespace legacy {\n\
             extern int DisableABIBreakingChecks;\n\
             __attribute__((visibility(\"hidden\"))) inline int *VerifyDisableABIBreakingChecks = &DisableABIBreakingChecks;\n\
             }\n",
        )
        .unwrap();
        fs::write(
            src.join("ABIBreak.cpp"),
            "#include \"build/abi-breaking.h\"\n\
             namespace legacy { int DisableABIBreakingChecks = 0; }\n",
        )
        .unwrap();
        let db = write_cdb(&root, &["src/ABIBreak.cpp"]);
        let args: Vec<OsString> = vec![
            "migrate".into(),
            "survey".into(),
            "--db".into(),
            db.into(),
            "--from".into(),
            "legacy".into(),
            "--to".into(),
            "acme".into(),
            "--owned".into(),
            src.into(),
            "--rebuilt".into(),
            build.into(),
            "--store".into(),
            store_dir.clone().into(),
            "--format".into(),
            "json".into(),
        ];

        // Seed the store with a current run so we have real round-0 shard + blob files on
        // disk.
        let (code0, out0, err0) = run_slip(&args);
        assert_eq!(code0, 0, "seed run failed:\n{err0}\n{out0}");
        let meta_path = fs::read_dir(&store_dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| {
                p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("survey."))
                    && p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("meta"))
            })
            .expect("survey.<plan>.meta");
        let orig_meta = fs::read_to_string(&meta_path).unwrap();
        assert!(
            orig_meta
                .contains(&format!("fact_epoch={}", slip_model::migrate::FACT_EXTRACTOR_EPOCH)),
            "expected current fact_epoch in survey meta:\n{orig_meta}"
        );
        SeededStore { root, args, store_dir, meta_path, orig_meta }
    }

    /// Corrupts the stored `OwnershipFact` blobs to have bit 5 = 0 and bit 0 = 1 (a
    /// pre-WP-254 extractor's output: the rebuilt root's entities read as dependencies),
    /// points the round-0 shards at those stale blobs, and writes `meta_text` into
    /// `survey.<plan>.meta`. A run that reuses round 0 then reports `S1 == 2`; one that
    /// re-maps reports `S1g == 2`.
    fn poison_with_meta(&self, meta_text: &str) {
        let store = Store::open(&self.store_dir, Access::Exclusive).expect("open store");
        let plan_hex =
            self.orig_meta.lines().find_map(|l| l.strip_prefix("plan=")).expect("plan= line");
        let plan_id = slip_model::Digest::from_hex(plan_hex).expect("plan digest");
        let plan_bytes = store.read_plan(&plan_id).unwrap().expect("plan bytes");
        let plan = Plan::from_bytes(&plan_bytes).expect("decode plan");
        for obs in &plan.observers {
            let sbytes =
                store.read_shard(&plan_id, Phase::Map, 0, &obs.id).unwrap().expect("round-0 shard");
            let mut shard = Shard::from_bytes(&sbytes).expect("decode shard");
            let facts = shard.facts.as_mut().expect("shard facts");
            let mut new_blobs = Vec::with_capacity(facts.blobs.len());
            for bid in &facts.blobs {
                let bbytes = fs::read(store.blob_path(bid)).expect("read blob");
                let mut blob = slip_model::migrate::FactBlob::from_bytes(&bbytes).expect("blob");
                let mut changed = false;
                for row in &mut blob.rows {
                    if row.kind == slip_model::migrate::FACT_KIND_OWNERSHIP {
                        let mut own =
                            slip_model::migrate::OwnershipFact::from_bytes(&row.payload).unwrap();
                        for e in own.entities.iter_mut().chain(own.local.iter_mut()) {
                            if e.rebuilt_opening {
                                e.rebuilt_opening = false;
                                e.dependency = true;
                                changed = true;
                            }
                        }
                        if changed {
                            row.payload = own.to_bytes();
                        }
                    }
                }
                if changed {
                    let nb = blob.to_bytes();
                    let nid = store.publish_blob(&nb).expect("publish stale blob");
                    new_blobs.push(nid);
                } else {
                    new_blobs.push(*bid);
                }
            }
            new_blobs.sort();
            new_blobs.dedup();
            facts.blobs = new_blobs;
            let spath = store.shard_path(&plan_id, Phase::Map, 0, &obs.id);
            fs::write(spath, shard.to_bytes()).expect("overwrite shard");
        }
        fs::write(&self.meta_path, meta_text).expect("write stale meta");
    }

    /// Re-runs the survey; returns `(S1, S1g)` from its JSON report.
    fn rerun(&self) -> (u64, u64) {
        let (code, out, err) = run_slip(&self.args);
        assert_eq!(code, 0, "stderr:\n{err}");
        let report = json::parse(out.as_bytes()).expect("valid JSON");
        let count = |k: &str| {
            report.get("stay_set").and_then(|s| s.get(k)).and_then(json::Value::as_u64).unwrap()
        };
        (count("s1_dependency"), count("s1g_generated"))
    }

    /// `orig_meta` with the `key=` line replaced by `line` (or dropped when `None`).
    fn meta_with(&self, key: &str, line: Option<&str>) -> String {
        let mut text = String::new();
        let mut seen = false;
        for l in self.orig_meta.lines() {
            if l.starts_with(&format!("{key}=")) {
                seen = true;
                if let Some(r) = line {
                    text.push_str(r);
                    text.push('\n');
                }
            } else {
                text.push_str(l);
                text.push('\n');
            }
        }
        assert!(seen, "no {key}= line in the seed meta:\n{}", self.orig_meta);
        text
    }
}

impl Drop for SeededStore {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// WP-254 FR1 (WA1): a `survey-store` written at an older `fact_epoch` (or without
/// `fact_epoch`, as before WP-254, where bit 5 `rebuilt_opening` is clear and a rebuilt
/// root opening was mis-recorded as `dependency = true`) MUST NOT be reused by
/// `can_reuse_round0`; running `slip migrate survey` must re-map and report `S1g == 2`,
/// `S1 == 0`.
#[test]
fn own_g_survey_store_from_older_fact_epoch_is_remapped() {
    let st = SeededStore::new("own-g-wa1-epoch");
    // Case 1: pre-WP-254 meta file with NO `fact_epoch=` line at all.
    st.poison_with_meta(&st.meta_with("fact_epoch", None));
    assert_eq!(st.rerun(), (0, 2), "missing fact_epoch must trigger re-map, not reuse");
    // Case 2: explicit older `fact_epoch=1`.
    st.poison_with_meta(&st.meta_with("fact_epoch", Some("fact_epoch=1")));
    assert_eq!(st.rerun(), (0, 2), "older fact_epoch=1 must trigger re-map, not reuse");
}

/// Design 254r §4, §7.4 (class D): the round-0 cache key is the running binary's content
/// digest. The positive control first: the poisoned store under its own meta is reused
/// (`S1 == 2`, so the poison reaches the report). Then a meta naming another binary's
/// digest re-maps (`S1g == 2`), as a rebuilt binary with an unchanged `fact_epoch` must.
#[test]
fn survey_store_reuse_rejects_other_tool_digest() {
    let st = SeededStore::new("own-g-tool-digest-other");
    assert!(st.orig_meta.contains("tool_digest="), "{}", st.orig_meta);
    st.poison_with_meta(&st.orig_meta);
    assert_eq!(st.rerun(), (2, 0), "control: the same binary reuses round 0");
    let other = format!("tool_digest={}", slip_model::hash::content_digest(b"another slip"));
    st.poison_with_meta(&st.meta_with("tool_digest", Some(&other)));
    assert_eq!(st.rerun(), (0, 2), "another binary's digest must re-map, not reuse");
}

/// Design 254r §4, §7.4 (class D): a meta without `tool_digest` (written before it
/// existed) is never reused.
#[test]
fn survey_store_reuse_rejects_missing_tool_digest() {
    let st = SeededStore::new("own-g-tool-digest-missing");
    st.poison_with_meta(&st.meta_with("tool_digest", None));
    assert_eq!(st.rerun(), (0, 2), "a meta without tool_digest must re-map, not reuse");
}
