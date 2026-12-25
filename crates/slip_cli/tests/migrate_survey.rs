//! End-to-end CLI integration tests for `slip migrate survey` (`spec/migrate.md` §10, WP-192).
//!
//! Verifies:
//! - Round-0 execution writes `<store>/basis.0` (`BASI` v1) and `<store>/census.json` (`slip.census.v1`).
//! - Round-0 shard carries section 40 (`facts`) and `m4.s0.fact_bytes` + `m4.s0.directive_table_passes == 1`.
//! - Re-running `slip migrate survey` on the same store with a modified `--policy` reuses round-0 shards
//!   without re-parsing (same shard mtimes and same `FactBlob` digests) while updating `basis.0`.
//! - Both policy errors of `09` §3.1 exit 3 with exact stderr messages.
//! - Both `--format text` and `--format json` (`slip.survey.v1`) are valid and deterministic.

#[path = "../../../tests/common/executable.rs"]
mod executable;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use slip_exec::store::{Access, Store};
use slip_model::json;
use slip_model::migrate::{
    BasisRoot, BlockDisposition, FACT_KIND_OWNED_REFS, FactBlob, FileBasisPart,
};
use slip_model::{Phase, Plan, Shard};
use slip_reduce::survey::{CENSUS_JSON_FORMAT, SURVEY_JSON_FORMAT};

fn test_root(name: &str) -> case_scratch::Scratch {
    case_scratch::Scratch::in_test_root_or_temp(&format!("slip-cli-wp192-{name}"))
        .unwrap()
        .canonicalized()
        .unwrap()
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
    let out = proc::program(slip_bin()).args(args).output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn wp4730_failed_alias_adl_surveys_with_its_route_set() {
    let root = test_root("failed-alias-adl-route");
    let source = r"
template<class T> T* arg();
template<class T> using adl_result = decltype(resolve(arg<T>()));
template<class...> using void_t = void;
template<class T, class = void> struct has_result { static constexpr bool value = false; };
template<class T> struct has_result<T, void_t<adl_result<T>>> {
    static constexpr bool value = true;
};
";
    for (file, declaration, check) in [
        ("missing.cpp", "", "!has_result<legacy::S>::value"),
        ("found.cpp", "int resolve(S*);", "has_result<legacy::S>::value"),
    ] {
        let path = root.join(file);
        fs::write(
            &path,
            format!("namespace legacy {{ struct S {{}}; {declaration} }}\n{source}\nstatic_assert({check});\n"),
        )
        .unwrap();
        clang_syntax_only(&root, &path);
    }

    let db = write_cdb(&root, &["missing.cpp", "found.cpp"]);
    let store_dir = root.join("store");
    let (code, _, err) = run_slip(&[
        "migrate".into(),
        "survey".into(),
        "--db".into(),
        db.into(),
        "--owned".into(),
        root.to_path_buf().into(),
        "--from".into(),
        "legacy".into(),
        "--to".into(),
        "acme".into(),
        "--store".into(),
        store_dir.clone().into(),
        "-j".into(),
        "1".into(),
    ]);
    // WP-4730 records a complete empty set for the miss and the selected
    // route for the successful substitution. Both observers can be folded.
    assert_eq!(code, 0, "{err}");
    assert!(store_dir.join("basis.0").is_file());

    let store = Store::open(&store_dir, Access::Shared).unwrap();
    let plan_id = store.find_plan("").unwrap()[0];
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
    assert_eq!(plan.observers.len(), 2);
    for observer in &plan.observers {
        let bytes = store.read_shard(&plan_id, Phase::Map, 0, &observer.id).unwrap().unwrap();
        let shard = Shard::from_bytes(&bytes).unwrap();
        assert_eq!(shard.outcome.status, slip_model::Status::Ok);
        assert_eq!(shard.outcome.errors, 0);
        assert!(shard.outcome.message.is_empty());
        assert!(shard.facts.is_some());
    }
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
        root.to_path_buf().into(),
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
    assert_production_folds_wired(&store_dir, &basis1, &basis2);

    assert_policy_errors(&root, &args1);
    let _ = fs::remove_dir_all(&root);
}

/// WP-300 (194r §2.3, W1): production folds `Wraps::Wired`. Run 2 stays
/// `legacy::pin_me()`, so `a.cpp`'s root opening is `Mixed`: the stayer is one
/// stayer run (keyed, inside the body) and the root refuses nothing. Run 1 (no
/// policy) has nothing to wrap. Kills "a production call site passes `Unwired`"
/// (it would write no run and refuse `stay_not_honoured`; WP-252's old assertion).
fn assert_production_folds_wired(store_dir: &Path, basis1: &BasisRoot, basis2: &BasisRoot) {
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
    assert!(b1.runs.is_empty(), "{b1:?}");
    let b2 = root_of(basis2);
    assert_eq!(b2.disposition, BlockDisposition::Mixed, "{b2:?}");
    assert!(b2.refusals.is_empty(), "Wired refuses nothing here: {b2:?}");
    assert_eq!(b2.runs.len(), 1, "Wired writes the stayer run: {b2:?}");
    let run = &b2.runs[0];
    assert_eq!(run.keys.len(), 1, "{b2:?}");
    assert!(b2.body_lo <= run.lo && run.lo < run.hi && run.hi <= b2.body_hi, "{b2:?}");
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
    let facts = shard1.facts.as_ref().expect("round-0 raw facts");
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
    let owned_refs_bytes = facts
        .blobs
        .iter()
        .map(|id| FactBlob::from_bytes(&store.read_blob(id).unwrap().unwrap()).unwrap())
        .filter_map(|blob| blob.row(FACT_KIND_OWNED_REFS).map(<[u8]>::len))
        .sum::<usize>();
    assert!(owned_refs_bytes > 0);
    assert_eq!(
        shard1.counters.iter().find(|c| c.name == "m4.survey.owned_refs_bytes").map(|c| c.value),
        Some(u64::try_from(owned_refs_bytes).unwrap()),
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
    let out = oracle::oracle()
        .compile()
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
        root.to_path_buf().into(),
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

// ---------------------------------------------------------------------------
// The round-0 key (design 254r2 §1, class D): a key inside every shard

/// A three-observer survey tree for the round-0 key tests (WP-254 FR3, design 254r2
/// §1): one rebuilt header declaring `ga`, `gb`, `gc` under `legacy` (S1g on a fresh
/// map), and `a.cpp`, `b.cpp`, `c.cpp`, each including it and its own owned header
/// `<x>.h` (an input that is not the main file, whose content is in the plan), defining
/// one of them and probing an absent `neg_<x>.h` (a negative input).
struct KeyTree {
    root: case_scratch::Scratch,
    db: PathBuf,
    src: PathBuf,
    build: PathBuf,
}

impl KeyTree {
    fn new(tag: &str, names: &[&str]) -> KeyTree {
        let root = test_root(tag);
        let src = root.join("src");
        let build = root.join("build");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&build).unwrap();
        let decls: String = names.iter().fold(String::new(), |mut d, n| {
            use std::fmt::Write as _;
            let _ = write!(d, "int g{n}(); ");
            d
        });
        fs::write(build.join("g.h"), format!("#pragma once\nnamespace legacy {{ {decls}}}\n"))
            .unwrap();
        let mut cpps = Vec::new();
        for n in names {
            fs::write(src.join(format!("{n}.cpp")), Self::cpp(n)).unwrap();
            fs::write(src.join(format!("{n}.h")), Self::header(n, "")).unwrap();
            cpps.push(format!("src/{n}.cpp"));
        }
        let refs: Vec<&str> = cpps.iter().map(String::as_str).collect();
        let db = write_cdb(&root, &refs);
        KeyTree { root, db, src, build }
    }

    fn cpp(n: &str) -> String {
        format!(
            "#include \"build/g.h\"\n#include \"src/{n}.h\"\n#if __has_include(\"neg_{n}.h\")\n#include \"neg_{n}.h\"\n#endif\n\
             namespace legacy {{ int g{n}() {{ return 1; }} }}\n"
        )
    }

    fn header(n: &str, extra: &str) -> String {
        format!("#pragma once\nnamespace legacy {{ int h{n}(); {extra}}}\n")
    }

    fn store(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn args(&self, store: &Path, extra: &[&str]) -> Vec<OsString> {
        let mut a: Vec<OsString> = vec![
            "migrate".into(),
            "survey".into(),
            "--db".into(),
            self.db.clone().into(),
            "--from".into(),
            "legacy".into(),
            "--to".into(),
            "acme".into(),
            "--owned".into(),
            self.src.clone().into(),
            "--rebuilt".into(),
            self.build.clone().into(),
            "--store".into(),
            store.into(),
            "--format".into(),
            "json".into(),
        ];
        a.extend(extra.iter().map(OsString::from));
        a
    }

    /// The JSON report of a survey on `store`.
    fn report(&self, store: &Path, extra: &[&str]) -> String {
        let (code, out, err) = run_slip(&self.args(store, extra));
        assert_eq!(code, 0, "stderr:\n{err}\nstdout:\n{out}");
        out
    }
}

impl Drop for KeyTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// `(S1, S1g)` of a JSON survey report.
fn stay_counts(report: &str) -> (u64, u64) {
    let v = json::parse(report.as_bytes()).expect("valid JSON");
    let n =
        |k: &str| v.get("stay_set").and_then(|s| s.get(k)).and_then(json::Value::as_u64).unwrap();
    (n("s1_dependency"), n("s1g_generated"))
}

/// The only plan of `store` and its observers in plan order (id, main file).
fn plan_of(store_dir: &Path) -> (slip_model::Digest, Vec<(slip_model::Digest, Vec<u8>)>) {
    let mut plans: Vec<PathBuf> = fs::read_dir(store_dir.join("plans"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    assert_eq!(plans.len(), 1, "{plans:?}");
    let path = plans.pop().unwrap();
    let plan = Plan::from_bytes(&fs::read(&path).unwrap()).unwrap();
    let id = slip_model::formats::content_id(&fs::read(&path).unwrap()).unwrap();
    (id, plan.observers.iter().map(|o| (o.id, o.main.path.clone())).collect())
}

/// Rewrites the round-0 shard of `observer` with `edit` (no validation beyond the
/// encoder's: the bytes are what another binary, or a damaged store, would leave).
fn edit_shard(
    store_dir: &Path,
    plan: &slip_model::Digest,
    observer: &slip_model::Digest,
    edit: impl FnOnce(&mut Shard, &Store),
) {
    let store = Store::open(store_dir, Access::Exclusive).expect("open store");
    let bytes = store.read_shard(plan, Phase::Map, 0, observer).unwrap().expect("round-0 shard");
    let mut shard = Shard::from_bytes(&bytes).expect("decode shard");
    edit(&mut shard, &store);
    fs::write(store.shard_path(plan, Phase::Map, 0, observer), shard.to_bytes())
        .expect("overwrite shard");
}

/// Replaces the shard's ownership facts with those a pre-WP-254 extractor wrote (a
/// rebuilt root's entities as dependencies): a run that reads them reports S1, one
/// that maps again reports S1g. "Another binary's output."
fn poison_facts(shard: &mut Shard, store: &Store) {
    let facts = shard.facts.as_mut().expect("shard facts");
    let mut blobs = Vec::with_capacity(facts.blobs.len());
    for id in &facts.blobs {
        let mut blob = FactBlob::from_bytes(&fs::read(store.blob_path(id)).unwrap()).unwrap();
        let mut changed = false;
        for row in &mut blob.rows {
            if row.kind == slip_model::migrate::FACT_KIND_OWNERSHIP {
                let mut own = slip_model::migrate::OwnershipFact::from_bytes(&row.payload).unwrap();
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
        blobs.push(if changed { store.publish_blob(&blob.to_bytes()).unwrap() } else { *id });
    }
    blobs.sort();
    blobs.dedup();
    facts.blobs = blobs;
}

/// Stamps the shard as another slip binary's.
fn restamp_other_tool(shard: &mut Shard) {
    shard.made_by.as_mut().expect("made_by").tool =
        slip_model::hash::content_digest(b"another slip binary");
}

/// The number of round-0 map run records of `plan` in `store_dir`.
fn map_runs(store_dir: &Path, plan: &slip_model::Digest) -> usize {
    let Ok(dir) = fs::read_dir(store_dir.join("runs").join(plan.to_string())) else { return 0 };
    dir.filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("map.0."))
        .count()
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let ty = e.file_type().unwrap();
        let dst = to.join(e.file_name());
        if ty.is_dir() {
            copy_dir(&e.path(), &dst);
        } else if ty.is_file() {
            fs::copy(e.path(), &dst).unwrap();
        }
    }
}

/// Review 254c WA-1 (class D; design 254r2 §1): another binary's shards stay in the
/// store, a run of this binary maps only `a.cpp`, then a full run. The shards the
/// partial run did not map were made by another binary, so the full run maps again:
/// `(S1, S1g) == (0, 2)`, never the reused `(2, 0)`.
#[test]
fn survey_store_partial_remap_does_not_reuse_other_binary_shards() {
    let t = KeyTree::new("key-partial", &["a", "b"]);
    let store = t.store("store");
    assert_eq!(stay_counts(&t.report(&store, &[])), (0, 2), "seed");
    let (plan, observers) = plan_of(&store);
    for (o, _) in &observers {
        edit_shard(&store, &plan, o, |s, st| {
            poison_facts(s, st);
            restamp_other_tool(s);
        });
    }
    let _ = t.report(&store, &["--only", "a.cpp"]);
    assert_eq!(stay_counts(&t.report(&store, &[])), (0, 2), "b.cpp's shard is another binary's");
}

/// Design 254r2 §1.1 (lifetime): an interrupted map of another binary replaced half
/// the shards and left no other trace. The full run maps again.
#[test]
fn survey_store_interrupted_remap_does_not_reuse_other_binary_shards() {
    let t = KeyTree::new("key-interrupted", &["a", "b"]);
    let store = t.store("store");
    assert_eq!(stay_counts(&t.report(&store, &[])), (0, 2), "seed");
    let (plan, observers) = plan_of(&store);
    let (o, _) = &observers[0];
    edit_shard(&store, &plan, o, |s, st| {
        poison_facts(s, st);
        restamp_other_tool(s);
    });
    let runs = map_runs(&store, &plan);
    assert_eq!(stay_counts(&t.report(&store, &[])), (0, 2), "the half another binary wrote");
    assert_eq!(map_runs(&store, &plan), runs + 1, "round 0 was mapped again");
}

/// Design 254r2 §6 R1 (positive control): the same key reuses round 0; no map run
/// record is added, and a poisoned store under this binary's own key is read as is
/// (the poison reaches the report, so the other tests see a reuse when one happens).
#[test]
fn survey_store_same_key_reuses() {
    let t = KeyTree::new("key-same", &["a", "b"]);
    let store = t.store("store");
    let seed = t.report(&store, &[]);
    let (plan, observers) = plan_of(&store);
    let runs = map_runs(&store, &plan);
    assert_eq!(runs, 1);
    assert_eq!(t.report(&store, &[]), seed, "reuse gives the same report");
    assert_eq!(map_runs(&store, &plan), runs, "no map run record is added");
    for (o, _) in &observers {
        edit_shard(&store, &plan, o, poison_facts);
    }
    assert_eq!(stay_counts(&t.report(&store, &[])), (2, 0), "the reused facts are read");
    assert_eq!(map_runs(&store, &plan), runs);
}

/// Design 254r2 §1.2: `survey.<plan>.meta` is never read. Absent, in fix round 2's
/// format with a matching digest, or garbage: the same behaviour (a store whose
/// shards another binary made is mapped again; one of this binary's is reused), and
/// the file is gone afterwards.
#[test]
fn survey_store_ignores_meta_file() {
    let t = KeyTree::new("key-meta", &["a", "b"]);
    let store = t.store("store");
    assert_eq!(stay_counts(&t.report(&store, &[])), (0, 2), "seed");
    let (plan, observers) = plan_of(&store);
    let meta = store.join(format!("survey.{plan}.meta"));
    assert!(!meta.exists(), "a survey writes no meta file");
    let exe = fs::read(slip_bin()).unwrap();
    let fr2 = format!(
        "plan={plan}\nfiles={}\nfrom=legacy\nto=acme\nslip=0\nkiln=0\nfact_epoch=2\ntool_digest={}\n",
        slip_model::hash::content_digest(b"files"),
        slip_model::hash::content_digest(&exe)
    );
    for text in [None, Some(fr2.as_str()), Some("\u{0}garbage\nplan=zz\n")] {
        // Another binary's shards: mapped again whatever the meta says.
        for (o, _) in &observers {
            edit_shard(&store, &plan, o, |s, st| {
                poison_facts(s, st);
                restamp_other_tool(s);
            });
        }
        if let Some(text) = text {
            fs::write(&meta, text).unwrap();
        }
        assert_eq!(stay_counts(&t.report(&store, &[])), (0, 2), "meta {text:?}");
        assert!(!meta.exists(), "the meta file is removed ({text:?})");
        // This binary's shards: reused whatever the meta says.
        if let Some(text) = text {
            fs::write(&meta, text).unwrap();
        }
        let runs = map_runs(&store, &plan);
        assert_eq!(stay_counts(&t.report(&store, &[])), (0, 2));
        assert_eq!(map_runs(&store, &plan), runs, "reused ({text:?})");
        assert!(!meta.exists());
    }
}

/// One way a stored shard's key can stop matching the run (design 254r2 §6 R1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum KeyPart {
    Tool,
    Files,
    From,
    To,
    InputContent,
    NegativeNowExists,
    MissingBlob,
    StatusNotOk,
    ErrorsNonZero,
    NoMadeBy,
    NoFacts,
    NoDigests,
}

impl KeyPart {
    const ALL: [KeyPart; 12] = [
        KeyPart::Tool,
        KeyPart::Files,
        KeyPart::From,
        KeyPart::To,
        KeyPart::InputContent,
        KeyPart::NegativeNowExists,
        KeyPart::MissingBlob,
        KeyPart::StatusNotOk,
        KeyPart::ErrorsNonZero,
        KeyPart::NoMadeBy,
        KeyPart::NoFacts,
        KeyPart::NoDigests,
    ];

    /// Exhaustive name & store-only classification (no `_` arm).
    fn name(self) -> &'static str {
        match self {
            KeyPart::Tool => "Tool",
            KeyPart::Files => "Files",
            KeyPart::From => "From",
            KeyPart::To => "To",
            KeyPart::InputContent => "InputContent",
            KeyPart::NegativeNowExists => "NegativeNowExists",
            KeyPart::MissingBlob => "MissingBlob",
            KeyPart::StatusNotOk => "StatusNotOk",
            KeyPart::ErrorsNonZero => "ErrorsNonZero",
            KeyPart::NoMadeBy => "NoMadeBy",
            KeyPart::NoFacts => "NoFacts",
            KeyPart::NoDigests => "NoDigests",
        }
    }

    fn mutates_source_tree(self) -> bool {
        match self {
            KeyPart::Tool
            | KeyPart::Files
            | KeyPart::From
            | KeyPart::To
            | KeyPart::MissingBlob
            | KeyPart::StatusNotOk
            | KeyPart::ErrorsNonZero
            | KeyPart::NoMadeBy
            | KeyPart::NoFacts
            | KeyPart::NoDigests => false,
            KeyPart::InputContent | KeyPart::NegativeNowExists => true,
        }
    }
}

/// Snapshot of every file under `dir` (sorted by relative path) and its exact
/// bytes, used to verify byte-for-byte source-tree restoration (WP-273 FR1 N-1).
fn snapshot_dir(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(root: &Path, cur: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for entry in fs::read_dir(cur).unwrap() {
            let entry = entry.unwrap();
            let p = entry.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = p.strip_prefix(root).unwrap().to_path_buf();
                out.push((rel, fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Snapshot of every directory and file under `dir` (sorted by relative path),
/// used to materialize a once-seeded fixture back to its original path without
/// re-running `slip migrate survey` (WP-488 F7).
struct TreeSnapshot {
    dirs: Vec<PathBuf>,
    files: Vec<(PathBuf, Vec<u8>)>,
}

impl TreeSnapshot {
    fn capture(root: &Path) -> Self {
        fn walk(
            root: &Path,
            cur: &Path,
            dirs: &mut Vec<PathBuf>,
            files: &mut Vec<(PathBuf, Vec<u8>)>,
        ) {
            for entry in fs::read_dir(cur).unwrap() {
                let entry = entry.unwrap();
                let p = entry.path();
                let rel = p.strip_prefix(root).unwrap().to_path_buf();
                if p.is_dir() {
                    dirs.push(rel);
                    walk(root, &p, dirs, files);
                } else {
                    files.push((rel, fs::read(&p).unwrap()));
                }
            }
        }
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        walk(root, root, &mut dirs, &mut files);
        dirs.sort();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        Self { dirs, files }
    }

    fn materialize(&self, root: &Path) {
        let _ = fs::remove_dir_all(root);
        fs::create_dir_all(root).unwrap();
        for dir in &self.dirs {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for (rel, bytes) in &self.files {
            fs::write(root.join(rel), bytes).unwrap();
        }
    }
}

/// Static paths of a [`SeededKeyMatrix`] materialized on demand at `root_dir`.
struct KeyTreeLayout {
    root_dir: PathBuf,
    db: PathBuf,
    src: PathBuf,
    build: PathBuf,
}

impl KeyTreeLayout {
    fn store(&self, name: &str) -> PathBuf {
        self.root_dir.join(name)
    }

    fn args(&self, store: &Path, extra: &[&str]) -> Vec<OsString> {
        let mut a: Vec<OsString> = vec![
            "migrate".into(),
            "survey".into(),
            "--db".into(),
            self.db.clone().into(),
            "--from".into(),
            "legacy".into(),
            "--to".into(),
            "acme".into(),
            "--owned".into(),
            self.src.clone().into(),
            "--rebuilt".into(),
            self.build.clone().into(),
            "--store".into(),
            store.into(),
            "--format".into(),
            "json".into(),
        ];
        a.extend(extra.iter().map(OsString::from));
        a
    }

    fn report(&self, store: &Path, extra: &[&str]) -> String {
        let (code, out, err) = run_slip(&self.args(store, extra));
        assert_eq!(code, 0, "stderr:\n{err}\nstdout:\n{out}");
        out
    }

    fn cold(&self) -> String {
        static NEXT_COLD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = NEXT_COLD.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let cold = self.store(&format!("cold-store-{id}"));
        let _ = fs::remove_dir_all(&cold);
        let out = self.report(&cold, &[]);
        fs::remove_dir_all(&cold).unwrap();
        out
    }
}

/// Seeded, poisoned three-observer fixture for the round-0 key matrix
/// (design 254r2 §1.3, §6 R1; split across named tests in WP-488).
///
/// The expensive `slip migrate survey` seed runs at most once per process in a
/// [`std::sync::OnceLock`], then its ~216 KiB tree is snapshotted in memory and
/// its scratch directory is dropped immediately. Active tests rematerialize
/// that snapshot on demand at the same canonical `root_dir` via an RAII mount
/// guard and remove `root_dir` when the last active holder finishes, so zero
/// re-seeding happens even at `--test-threads=1` and zero scratch directories
/// survive process exit (WP-488 F6, F7).
struct SeededKeyMatrix {
    tree: KeyTreeLayout,
    snapshot: TreeSnapshot,
    initial_src: Vec<(PathBuf, Vec<u8>)>,
    seeded: PathBuf,
    cold: String,
    plan: slip_model::Digest,
    observers: Vec<(slip_model::Digest, Vec<u8>)>,
}

static KEY_MATRIX_SEED_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

fn emit_key_matrix_seed_counts(test_name: &str) {
    let seeds = KEY_MATRIX_SEED_COUNT.load(std::sync::atomic::Ordering::Relaxed);
    let _ = std::io::Write::write_all(
        &mut std::io::stderr(),
        format!("wp488_seeds test={test_name} seeds={seeds}\n").as_bytes(),
    );
}

impl SeededKeyMatrix {
    fn new(tag: &str, seed_counter: &std::sync::atomic::AtomicUsize) -> Self {
        seed_counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tree = KeyTree::new(tag, &["a", "b", "c"]);
        let initial_src = snapshot_dir(&tree.src);
        let seeded = tree.store("seeded");
        let cold = tree.report(&seeded, &[]);
        assert_eq!(stay_counts(&cold), (0, 3), "seed");
        let (plan, observers) = plan_of(&seeded);
        for (o, _) in &observers {
            edit_shard(&seeded, &plan, o, poison_facts);
        }
        let snapshot = TreeSnapshot::capture(&tree.root);
        let layout = KeyTreeLayout {
            root_dir: tree.root.path().to_path_buf(),
            db: tree.db.clone(),
            src: tree.src.clone(),
            build: tree.build.clone(),
        };
        // Drop `tree` immediately so the `OnceLock` owns no live directory on disk.
        drop(tree);
        Self { tree: layout, snapshot, initial_src, seeded, cold, plan, observers }
    }
}

static KEY_MATRIX_FIXTURE: std::sync::OnceLock<SeededKeyMatrix> = std::sync::OnceLock::new();
static KEY_MATRIX_RW: std::sync::RwLock<()> = std::sync::RwLock::new(());
static KEY_MATRIX_ACTIVE_READERS: std::sync::Mutex<usize> = std::sync::Mutex::new(0);

fn shared_key_matrix() -> &'static SeededKeyMatrix {
    KEY_MATRIX_FIXTURE.get_or_init(|| SeededKeyMatrix::new("key-matrix", &KEY_MATRIX_SEED_COUNT))
}

/// Shared read mount guard for store-only matrix tests: holds `KEY_MATRIX_RW`
/// in read mode so all 30 store-only tests run concurrently; materializes the
/// in-memory snapshot when active readers go `0 -> 1` and removes `root_dir`
/// while holding `KEY_MATRIX_ACTIVE_READERS` (before releasing the read lock)
/// when active readers go `1 -> 0`.
struct StoreMatrixMount {
    fixture: &'static SeededKeyMatrix,
    _read: std::sync::RwLockReadGuard<'static, ()>,
}

impl Drop for StoreMatrixMount {
    fn drop(&mut self) {
        let mut active =
            KEY_MATRIX_ACTIVE_READERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *active -= 1;
        if *active == 0 {
            let _ = fs::remove_dir_all(&self.fixture.tree.root_dir);
        }
    }
}

/// Exclusive write mount guard for tree-mutating matrix tests (`InputContent`,
/// `NegativeNowExists`): holds `KEY_MATRIX_RW` in write mode (guaranteed zero
/// active readers), materializes the in-memory snapshot on entry, and removes
/// `root_dir` on drop before releasing the write lock.
struct TreeMatrixMount {
    fixture: &'static SeededKeyMatrix,
    _write: std::sync::RwLockWriteGuard<'static, ()>,
}

impl Drop for TreeMatrixMount {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.fixture.tree.root_dir);
    }
}

/// Once-per-process shared fixture acquired in read mode for concurrent
/// store-only key-matrix tests (WP-488 F3, F6, F7).
fn acquire_store_key_matrix() -> StoreMatrixMount {
    let fixture = shared_key_matrix();
    let read = KEY_MATRIX_RW.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut active =
        KEY_MATRIX_ACTIVE_READERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if *active == 0 {
        fixture.snapshot.materialize(&fixture.tree.root_dir);
    }
    *active += 1;
    drop(active);
    StoreMatrixMount { fixture, _read: read }
}

/// Same once-per-process shared fixture acquired in exclusive write mode for
/// tree-mutating key-matrix tests (`InputContent` and `NegativeNowExists`,
/// WP-488 F3, F6, F7), so the process seeds only once total (matching `main`)
/// and never leaves a scratch directory on disk after exit.
fn acquire_tree_key_matrix(part: KeyPart) -> TreeMatrixMount {
    assert!(part.mutates_source_tree(), "{part:?} does not mutate the source tree");
    let fixture = shared_key_matrix();
    let write = KEY_MATRIX_RW.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    fixture.snapshot.materialize(&fixture.tree.root_dir);
    TreeMatrixMount { fixture, _write: write }
}

/// Runs one `(part, pos)` cell against `m` (design 254r2 §1.3, §6 R1, class D).
#[allow(clippy::too_many_lines, reason = "the key matrix: every key part at every position")]
fn run_key_matrix_cell(m: &SeededKeyMatrix, part: KeyPart, pos: usize) {
    let t = &m.tree;
    let plan = m.plan;
    let (o, main) = &m.observers[pos];
    let case = format!("{part:?} at observer {pos}");
    let store = t.store(&format!("case-{}-{pos}", part.name()));
    let _ = fs::remove_dir_all(&store);
    copy_dir(&m.seeded, &store);
    let stem = Path::new(std::ffi::OsStr::new(std::str::from_utf8(main).unwrap()))
        .file_stem()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let mut created: Option<PathBuf> = None;
    match part {
        KeyPart::Tool => edit_shard(&store, &plan, o, |s, _| restamp_other_tool(s)),
        KeyPart::Files => edit_shard(&store, &plan, o, |s, _| {
            s.made_by.as_mut().unwrap().files = slip_model::hash::content_digest(b"other lists");
        }),
        KeyPart::From => edit_shard(&store, &plan, o, |s, _| {
            s.facts.as_mut().unwrap().rule.from = vec![b"older".to_vec()];
        }),
        KeyPart::To => edit_shard(&store, &plan, o, |s, _| {
            s.facts.as_mut().unwrap().rule.to = vec![b"newer".to_vec()];
        }),
        KeyPart::InputContent => {
            let extra = format!("int x{stem}(); ");
            fs::write(t.src.join(format!("{stem}.h")), KeyTree::header(&stem, &extra)).unwrap();
        }
        KeyPart::NegativeNowExists => {
            let store_h = Store::open(&store, Access::Exclusive).unwrap();
            let bytes = store_h.read_shard(&plan, Phase::Map, 0, o).unwrap().unwrap();
            let shard = Shard::from_bytes(&bytes).unwrap();
            let want = t.src.join(format!("neg_{stem}.h"));
            let negs = shard.negatives.expect("negatives");
            assert!(
                negs.iter().any(|n| n.as_slice() == want.as_os_str().as_encoded_bytes()),
                "{case}: {} is a negative input: {negs:?}",
                want.display()
            );
            fs::write(&want, format!("namespace legacy {{ int n{stem}(); }}\n")).unwrap();
            created = Some(want);
        }
        KeyPart::MissingBlob => {
            let store_h = Store::open(&store, Access::Exclusive).unwrap();
            let bytes = store_h.read_shard(&plan, Phase::Map, 0, o).unwrap().unwrap();
            let shard = Shard::from_bytes(&bytes).unwrap();
            let blob = shard.facts.unwrap().blobs[0];
            fs::remove_file(store_h.blob_path(&blob)).unwrap();
        }
        KeyPart::StatusNotOk => edit_shard(&store, &plan, o, |s, _| {
            s.outcome = slip_model::Outcome {
                status: slip_model::Status::Diagnosed,
                errors: 1,
                warnings: 0,
                message: "poisoned".to_owned(),
            };
            s.digests = None;
            s.names = None;
        }),
        KeyPart::ErrorsNonZero => edit_shard(&store, &plan, o, |s, _| {
            // WP-273 FR1 SF-1: keep `Status::Ok`, `digests`, `names`,
            // `facts`, and `made_by` intact so `survey_key::valid`'s
            // outcome check is unmasked by `NoDigests` (`digests::violation`
            // forbids `digests` when `status != Status::Ok`).
            s.outcome.errors = 1;
        }),
        KeyPart::NoMadeBy => edit_shard(&store, &plan, o, |s, _| s.made_by = None),
        KeyPart::NoFacts => edit_shard(&store, &plan, o, |s, _| {
            s.facts = None;
            s.made_by = None;
        }),
        KeyPart::NoDigests => edit_shard(&store, &plan, o, |s, _| {
            s.digests = None;
            s.names = None;
        }),
    }
    // Store-only mutations leave the source tree unchanged, so their
    // expected report is the initial `cold` report (WP-273). Every
    // `KeyPart` chooses explicitly (no `_` arm).
    let want = match part {
        KeyPart::Tool
        | KeyPart::Files
        | KeyPart::From
        | KeyPart::To
        | KeyPart::MissingBlob
        | KeyPart::StatusNotOk
        | KeyPart::ErrorsNonZero
        | KeyPart::NoMadeBy
        | KeyPart::NoFacts
        | KeyPart::NoDigests => {
            if matches!(part, KeyPart::Tool) && pos == 0 {
                let control = t.store("control");
                let _ = fs::remove_dir_all(&control);
                copy_dir(&m.seeded, &control);
                assert_eq!(
                    stay_counts(&t.report(&control, &[])),
                    (3, 0),
                    "control: the poison is reused"
                );
                fs::remove_dir_all(&control).unwrap();
                assert_eq!(t.cold(), m.cold, "cold is deterministic over an unchanged tree");
            }
            m.cold.clone()
        }
        KeyPart::InputContent | KeyPart::NegativeNowExists => t.cold(),
    };
    let got = t.report(&store, &[]);
    assert_eq!(got, want, "{case}: the run must equal a cold store's");
    if matches!(part, KeyPart::InputContent | KeyPart::NegativeNowExists) {
        assert_ne!(want, m.cold, "{case}: the change reaches the report");
    }
    // Restore the tree and verify byte-for-byte restoration (WP-273 FR1 N-1).
    if let Some(p) = created {
        fs::remove_file(p).unwrap();
    }
    if matches!(part, KeyPart::InputContent) {
        fs::write(t.src.join(format!("{stem}.h")), KeyTree::header(&stem, "")).unwrap();
    }
    assert_eq!(
        snapshot_dir(&t.src),
        m.initial_src,
        "{case}: source tree must be restored byte-for-byte"
    );
    fs::remove_dir_all(&store).unwrap();
}

fn run_key_matrix_store_case(part: KeyPart, pos: usize, test_name: &str) {
    let started = std::time::Instant::now();
    let mount = acquire_store_key_matrix();
    run_key_matrix_cell(mount.fixture, part, pos);
    emit_key_matrix_seed_counts(test_name);
    let _ = std::io::Write::write_all(
        &mut std::io::stderr(),
        format!("wp488_timing test={test_name} elapsed_s={:.2}\n", started.elapsed().as_secs_f64())
            .as_bytes(),
    );
}

fn run_key_matrix_tree_case(part: KeyPart, pos: usize, test_name: &str) {
    let started = std::time::Instant::now();
    let mount = acquire_tree_key_matrix(part);
    run_key_matrix_cell(mount.fixture, part, pos);
    emit_key_matrix_seed_counts(test_name);
    let _ = std::io::Write::write_all(
        &mut std::io::stderr(),
        format!("wp488_timing test={test_name} elapsed_s={:.2}\n", started.elapsed().as_secs_f64())
            .as_bytes(),
    );
}

/// WP-488 F1: one macro emits both `MATRIX_STORE_CASES` and the 30 store-only
/// `#[test]` functions (10 `KeyPart`s × 3 observers) so
/// `survey_store_key_matrix_covers_all_key_parts` reads the exact list the
/// tests execute.
macro_rules! key_matrix_store_tests {
    ($($name:ident => ($part:expr, $pos:expr)),+ $(,)?) => {
        const MATRIX_STORE_CASES: &[(KeyPart, usize)] = &[$(($part, $pos)),+];
        $(
            #[test]
            fn $name() {
                run_key_matrix_store_case($part, $pos, stringify!($name));
            }
        )+
    };
}

/// WP-488 F1: one macro emits both `MATRIX_TREE_CASES` and the 6 tree-mutating
/// `#[test]` functions (2 `KeyPart`s × 3 observers) so
/// `survey_store_key_matrix_covers_all_key_parts` reads the exact list the
/// tests execute.
macro_rules! key_matrix_tree_tests {
    ($($name:ident => ($part:expr, $pos:expr)),+ $(,)?) => {
        const MATRIX_TREE_CASES: &[(KeyPart, usize)] = &[$(($part, $pos)),+];
        $(
            #[test]
            fn $name() {
                run_key_matrix_tree_case($part, $pos, stringify!($name));
            }
        )+
    };
}

key_matrix_store_tests! {
    survey_store_key_matrix_store_tool_obs_0 => (KeyPart::Tool, 0),
    survey_store_key_matrix_store_tool_obs_1 => (KeyPart::Tool, 1),
    survey_store_key_matrix_store_tool_obs_2 => (KeyPart::Tool, 2),
    survey_store_key_matrix_store_files_obs_0 => (KeyPart::Files, 0),
    survey_store_key_matrix_store_files_obs_1 => (KeyPart::Files, 1),
    survey_store_key_matrix_store_files_obs_2 => (KeyPart::Files, 2),
    survey_store_key_matrix_store_from_obs_0 => (KeyPart::From, 0),
    survey_store_key_matrix_store_from_obs_1 => (KeyPart::From, 1),
    survey_store_key_matrix_store_from_obs_2 => (KeyPart::From, 2),
    survey_store_key_matrix_store_to_obs_0 => (KeyPart::To, 0),
    survey_store_key_matrix_store_to_obs_1 => (KeyPart::To, 1),
    survey_store_key_matrix_store_to_obs_2 => (KeyPart::To, 2),
    survey_store_key_matrix_store_missing_blob_obs_0 => (KeyPart::MissingBlob, 0),
    survey_store_key_matrix_store_missing_blob_obs_1 => (KeyPart::MissingBlob, 1),
    survey_store_key_matrix_store_missing_blob_obs_2 => (KeyPart::MissingBlob, 2),
    survey_store_key_matrix_store_status_not_ok_obs_0 => (KeyPart::StatusNotOk, 0),
    survey_store_key_matrix_store_status_not_ok_obs_1 => (KeyPart::StatusNotOk, 1),
    survey_store_key_matrix_store_status_not_ok_obs_2 => (KeyPart::StatusNotOk, 2),
    survey_store_key_matrix_store_errors_non_zero_obs_0 => (KeyPart::ErrorsNonZero, 0),
    survey_store_key_matrix_store_errors_non_zero_obs_1 => (KeyPart::ErrorsNonZero, 1),
    survey_store_key_matrix_store_errors_non_zero_obs_2 => (KeyPart::ErrorsNonZero, 2),
    survey_store_key_matrix_store_no_made_by_obs_0 => (KeyPart::NoMadeBy, 0),
    survey_store_key_matrix_store_no_made_by_obs_1 => (KeyPart::NoMadeBy, 1),
    survey_store_key_matrix_store_no_made_by_obs_2 => (KeyPart::NoMadeBy, 2),
    survey_store_key_matrix_store_no_facts_obs_0 => (KeyPart::NoFacts, 0),
    survey_store_key_matrix_store_no_facts_obs_1 => (KeyPart::NoFacts, 1),
    survey_store_key_matrix_store_no_facts_obs_2 => (KeyPart::NoFacts, 2),
    survey_store_key_matrix_store_no_digests_obs_0 => (KeyPart::NoDigests, 0),
    survey_store_key_matrix_store_no_digests_obs_1 => (KeyPart::NoDigests, 1),
    survey_store_key_matrix_store_no_digests_obs_2 => (KeyPart::NoDigests, 2),
}

key_matrix_tree_tests! {
    survey_store_key_matrix_tree_input_content_obs_0 => (KeyPart::InputContent, 0),
    survey_store_key_matrix_tree_input_content_obs_1 => (KeyPart::InputContent, 1),
    survey_store_key_matrix_tree_input_content_obs_2 => (KeyPart::InputContent, 2),
    survey_store_key_matrix_tree_negative_now_exists_obs_0 => (KeyPart::NegativeNowExists, 0),
    survey_store_key_matrix_tree_negative_now_exists_obs_1 => (KeyPart::NegativeNowExists, 1),
    survey_store_key_matrix_tree_negative_now_exists_obs_2 => (KeyPart::NegativeNowExists, 2),
}

fn probe_all_key_matrix_fixtures(test_name: &str) {
    let mount = acquire_store_key_matrix();
    assert_eq!(mount.fixture.observers.len(), 3);
    assert!(mount.fixture.tree.src.is_dir());
    assert!(mount.fixture.seeded.is_dir());
    drop(mount);
    for part in [KeyPart::InputContent, KeyPart::NegativeNowExists] {
        let mount = acquire_tree_key_matrix(part);
        assert_eq!(mount.fixture.observers.len(), 3);
        assert!(mount.fixture.tree.src.is_dir());
        assert!(mount.fixture.seeded.is_dir());
    }
    emit_key_matrix_seed_counts(test_name);
}

/// First sequential fixture probe (used by
/// `survey_store_key_matrix_leaves_no_scratch_dirs` at `--test-threads=1` to
/// prove once-per-process seeding and zero scratch leak, WP-488 F6, F7).
#[test]
fn survey_store_key_matrix_store_fixture_probe_a() {
    probe_all_key_matrix_fixtures("survey_store_key_matrix_store_fixture_probe_a");
}

/// Second sequential fixture probe: runs with zero overlap after `_probe_a`
/// under `--test-threads=1`, proving the shared fixture never re-seeds and
/// rematerializes cleanly on demand (WP-488 F7).
#[test]
fn survey_store_key_matrix_store_fixture_probe_b() {
    probe_all_key_matrix_fixtures("survey_store_key_matrix_store_fixture_probe_b");
}

/// WP-488 F6 & F7: running both sequential fixture probes in a child
/// `migrate_survey` process at `--test-threads=1` (zero overlap between tests)
/// seeds the key-matrix fixture at most once per process (exact count 1) and
/// leaves no `slip-cli-wp192-key-matrix-*` directory in `SLIP_TEST_ROOT` after
/// process exit.
#[test]
fn survey_store_key_matrix_leaves_no_scratch_dirs() {
    let scratch = test_root("key-matrix-hygiene");
    let child_root = scratch.path().join("child-root");
    fs::create_dir_all(&child_root).unwrap();
    let exe = std::env::current_exe().unwrap();
    let out = proc::program(&exe)
        .env("SLIP_TEST_ROOT", &child_root)
        .args(["survey_store_key_matrix_store_fixture_probe_", "--test-threads=1", "--nocapture"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "child fixture probes failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let mut seen_probes = std::collections::BTreeSet::new();
    for line in stderr.lines() {
        let Some(rest) = line.strip_prefix("wp488_seeds ") else { continue };
        let mut test_name = "";
        let mut seeds = None;
        for tok in rest.split_whitespace() {
            if let Some(v) = tok.strip_prefix("test=") {
                test_name = v;
            } else if let Some(v) = tok.strip_prefix("seeds=") {
                seeds = v.parse::<usize>().ok();
            }
        }
        assert!(!test_name.is_empty(), "malformed wp488_seeds line `{line}` in stderr:\n{stderr}");
        let seeds = seeds.expect("seed count");
        assert_eq!(
            seeds, 1,
            "fixture re-seeded under --test-threads=1 at {test_name}: seeds={seeds} (expected 1)"
        );
        seen_probes.insert(test_name.to_owned());
    }
    assert_eq!(
        seen_probes,
        std::collections::BTreeSet::from([
            "survey_store_key_matrix_store_fixture_probe_a".to_owned(),
            "survey_store_key_matrix_store_fixture_probe_b".to_owned(),
        ]),
        "expected both sequential fixture probes to run:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let survivors: Vec<String> = fs::read_dir(&child_root)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("slip-cli-wp192-key-matrix-"))
        .collect();
    assert!(survivors.is_empty(), "key-matrix fixture roots survived process exit: {survivors:?}");
}

/// WP-488: the union of the split `survey_store_key_matrix_*` tests covers
/// every `KeyPart` × observer position exactly once, with store-only and
/// tree-mutating groups cleanly separated.
#[test]
fn survey_store_key_matrix_covers_all_key_parts() {
    let mut seen_cells = std::collections::BTreeSet::new();
    for &(part, pos) in MATRIX_STORE_CASES {
        assert!(
            !part.mutates_source_tree(),
            "{part:?} mutates the source tree and must not share the read-only fixture"
        );
        assert!(
            seen_cells.insert((part, pos)),
            "{part:?} at observer {pos} appears in more than one matrix test"
        );
    }
    for &(part, pos) in MATRIX_TREE_CASES {
        assert!(
            part.mutates_source_tree(),
            "{part:?} does not mutate the source tree and belongs in MATRIX_STORE_CASES"
        );
        assert!(
            seen_cells.insert((part, pos)),
            "{part:?} at observer {pos} appears in more than one matrix test"
        );
    }
    let mut expected_cells = std::collections::BTreeSet::new();
    for part in KeyPart::ALL {
        for pos in 0..3 {
            expected_cells.insert((part, pos));
        }
    }
    assert_eq!(
        seen_cells, expected_cells,
        "split matrix tests must cover every (KeyPart, observer_pos) cell exactly once"
    );
    let mut cases: Vec<String> =
        seen_cells.iter().map(|(part, pos)| format!("{}:{pos}", part.name())).collect();
    cases.sort();
    let digest = slip_model::hash::content_digest(cases.join("\n").as_bytes());
    eprintln!("survey_store_key_matrix cases={} digest={digest}", cases.len());
    assert_eq!(cases.len(), 36);
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

/// The `exact` observer of the WP-255 witness census: the one lookup through its
/// directive finds a declaration under `--from`, and Kiln answers exactly.
const WP255_EXACT_WITNESS: &str = "namespace legacy { constexpr int f() { return 7; } }
using namespace legacy;
static_assert(f() == 7);
";

/// The `unknown` observer of the WP-255 witness census: a defaulted comparison's
/// member lookup can reach `legacy::operator==` through `mid`'s directive (the one
/// recorded: `using namespace mid;` nominates no namespace under `--from`) and
/// records no candidates, so Kiln cannot answer exactly.
const WP255_UNKNOWN_WITNESS: &str = "struct V { int x; };
namespace legacy { constexpr bool operator==(V, long) { return false; } }
namespace mid { using namespace legacy; }
namespace other { struct W {}; constexpr bool operator==(W, W) { return true; } }
using namespace mid;
struct P { other::W w; constexpr bool operator==(const P &) const = default; };
static_assert(P{} == P{});
";

/// A `udir_witness` object as name -> count.
fn witness_counts(v: Option<&json::Value>) -> Vec<(String, u64)> {
    v.and_then(json::Value::as_object)
        .expect("a udir_witness object")
        .iter()
        .map(|(k, n)| (k.clone(), n.as_u64().expect("a count")))
        .collect()
}

/// WP-255 (`spec/migrate.md` kind 21, census): `census.json` counts the owned
/// directives under `--from` by Kiln's witness answer, `exact` or `unknown`, and the
/// unknown ones by each reason of their gaps (`m4.survey.udir_witness.*`, summed
/// over observers). Review finding: no test read a non-zero count.
#[test]
fn wp255_census_counts_directive_witnesses_by_reason() {
    let root = test_root("wp255-witness-census");
    for (file, source) in
        [("exact.cpp", WP255_EXACT_WITNESS), ("unknown.cpp", WP255_UNKNOWN_WITNESS)]
    {
        let path = root.join(file);
        fs::write(&path, source).unwrap();
        clang_syntax_only(&root, &path);
    }
    let db = write_cdb(&root, &["exact.cpp", "unknown.cpp"]);
    let store_dir = root.join("store");
    let (code, out, err) = run_slip(&[
        "migrate".into(),
        "survey".into(),
        "--db".into(),
        db.into(),
        "--owned".into(),
        root.to_path_buf().into(),
        "--from".into(),
        "legacy".into(),
        "--to".into(),
        "acme".into(),
        "--store".into(),
        store_dir.clone().into(),
        "-j".into(),
        "1".into(),
    ]);
    assert_eq!(code, 0, "{err}\n{out}");
    let census = json::parse(&fs::read(store_dir.join("census.json")).unwrap()).unwrap();
    assert_eq!(
        witness_counts(census.get("udir_witness")),
        [
            ("exact".to_owned(), 1),
            ("gap.unrecorded_candidates".to_owned(), 1),
            ("unknown".to_owned(), 1)
        ],
        "{census:?}"
    );
    let _ = fs::remove_dir_all(&root);
}

/// WP-482 item A: a worker launched from a different binary (or a binary
/// replaced on disk mid-run) refuses a coordinator's `(dev, ino, digest)` hint
/// when its own `/proc/self/exe` has a different `(dev, ino)`, hashes itself
/// locally instead, and produces a shard stamped with its own digest rather
/// than the coordinator's — so the coordinator detects `"workers ran another
/// slip binary"` and never reuses a stale store made by another binary.
#[cfg(target_os = "linux")]
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "runs end-to-end distinct-binary worker and stale-store reuse checks"
)]
fn wp482_different_worker_binary_and_stale_store_are_refused() {
    use std::os::unix::fs::MetadataExt as _;

    use slip_exec::admission::Config;
    use slip_exec::jobserver::Pool;
    use slip_exec::pool::{self, JobExtra, Options, WorkerCommand};
    use slip_exec::process::ProcSampler;
    use slip_exec::worker::ImageIdentity;
    use slip_model::transform::Ownership;

    let root = test_root("wp482-other-bin");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("a.cpp"), "namespace legacy { int f() { return 1; } }\n").unwrap();
    let db = write_cdb(&src, &["a.cpp"]);
    let store_dir = root.join("store");

    // 1. Seed the store with `slip_bin()` to get the plan and observer id.
    let (code, out, err) = run_slip(&[
        "migrate".into(),
        "survey".into(),
        "--db".into(),
        db.clone().into(),
        "--owned".into(),
        src.clone().into(),
        "--from".into(),
        "legacy".into(),
        "--to".into(),
        "acme".into(),
        "--store".into(),
        store_dir.clone().into(),
        "-j".into(),
        "1".into(),
    ]);
    assert_eq!(code, 0, "{err}\n{out}");
    let (plan_id, observers) = plan_of(&store_dir);
    assert_eq!(observers.len(), 1);
    let obs_id = observers[0].0;

    let orig_path = slip_bin();
    let orig_meta = fs::metadata(&orig_path).unwrap();
    let orig_bytes = fs::read(&orig_path).unwrap();
    let orig_digest = slip_model::hash::content_digest(&orig_bytes);

    // Confirm `slip_bin()` stamped the round-0 shard with its own digest.
    let store = Store::open(&store_dir, Access::Exclusive).unwrap();
    let shard_orig =
        Shard::from_bytes(&store.read_shard(&plan_id, Phase::Map, 0, &obs_id).unwrap().unwrap())
            .unwrap();
    assert_eq!(shard_orig.made_by.expect("made_by").tool, orig_digest);

    // 2. Create a distinct executable `slip_other` (different inode and digest:
    //    ELF ignores a trailing byte, while BLAKE3 and `(dev, ino)` both change).
    let other_path = root.join("slip_other");
    let mut other_bytes = orig_bytes;
    other_bytes.push(0);
    executable::write_executable(&other_path, &other_bytes).unwrap();
    let other_digest = slip_model::hash::content_digest(&other_bytes);
    assert_ne!(other_digest, orig_digest);

    // 3. Drive `slip_other __worker` while sending `orig_path`'s `(dev, ino, digest)`
    //    as `ToWorker::Image` (simulating a worker running another binary or a
    //    binary replaced on disk mid-run). `slip_other` MUST reject the hint and
    //    hash itself locally, stamping `other_digest` instead of `orig_digest`.
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
    let ownership = Ownership {
        owned: vec![src.to_str().unwrap().as_bytes().to_vec()],
        readonly: vec![],
        rebuilt: vec![],
    };
    let files_id = store.publish_blob(&ownership.to_bytes()).unwrap();
    let extra = JobExtra { transform: None, post: None, files: Some(files_id), base_image: None };
    let mut opts = Options::new(1, Config::with_budget(0));
    opts.image_identity =
        Some(ImageIdentity { dev: orig_meta.dev(), ino: orig_meta.ino(), digest: orig_digest });
    let worker = WorkerCommand {
        program: other_path.clone(),
        args: vec![
            "__worker".into(),
            "--worker-jobs".into(),
            "1".into(),
            "--worker-stack".into(),
            (64u64 << 20).to_string().into(),
            "--survey-from".into(),
            "legacy".into(),
            "--survey-to".into(),
            "acme".into(),
        ],
        env_remove: vec![],
    };
    let tokens = Pool::none().with_jobs(1);
    let summary = pool::run_with(
        &store,
        &plan_id,
        &plan.observers,
        Phase::Map,
        0,
        &extra,
        &worker,
        &opts,
        &tokens,
        &ProcSampler,
    )
    .unwrap();
    assert_eq!(summary.statuses[slip_model::Status::Ok as usize], 1);
    let shard_other =
        Shard::from_bytes(&store.read_shard(&plan_id, Phase::Map, 0, &obs_id).unwrap().unwrap())
            .unwrap();
    assert_eq!(
        shard_other.made_by.expect("made_by").tool,
        other_digest,
        "worker from another binary must reject coordinator's (dev, ino) hint and hash locally"
    );
    drop(store);

    // 4. Stale store made by `slip_other` must NOT be reused by `slip_bin()`
    //    (even if a bogus environment variable is set).
    let runs_before = map_runs(&store_dir, &plan_id);
    let out = proc::program(slip_bin())
        .env("SLIP_IMAGE_DIGEST", other_digest.to_string())
        .args([
            "migrate",
            "survey",
            "--db",
            db.to_str().unwrap(),
            "--owned",
            src.to_str().unwrap(),
            "--from",
            "legacy",
            "--to",
            "acme",
            "--store",
            store_dir.to_str().unwrap(),
            "-j",
            "1",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        map_runs(&store_dir, &plan_id),
        runs_before + 1,
        "stale shard from another binary must be remapped, not reused"
    );
    let store = Store::open(&store_dir, Access::Shared).unwrap();
    let shard_remapped =
        Shard::from_bytes(&store.read_shard(&plan_id, Phase::Map, 0, &obs_id).unwrap().unwrap())
            .unwrap();
    assert_eq!(shard_remapped.made_by.expect("made_by").tool, orig_digest);
}

/// WP-482 item A (F4): in `migrate survey` on Linux, the coordinator hashes
/// its own executable exactly once and every worker accepts the `(dev, ino)`
/// hint and performs 0 local image hashes. Kills removing `options.image_identity`
/// in `migrate_survey::run_survey_pool`.
#[cfg(target_os = "linux")]
#[test]
fn wp482_migrate_survey_hashes_once_in_coordinator_zero_in_workers() {
    let t = KeyTree::new("wp482-survey-hash-counts", &["a", "b"]);
    let store = t.store("store");
    let log_dir = t.root.join("hash-log");
    fs::create_dir_all(&log_dir).unwrap();
    let args = t.args(&store, &[]);
    let out = proc::program(slip_bin())
        .env("SLIP_IMAGE_HASH_LOG", &log_dir)
        .args(&args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "migrate survey failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let mut coord_counts = Vec::new();
    let mut worker_counts = Vec::new();
    for entry in fs::read_dir(&log_dir).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        let count: usize = fs::read_to_string(entry.path()).unwrap().trim().parse().unwrap();
        if name.starts_with("coordinator.") {
            coord_counts.push(count);
        } else if name.starts_with("worker.") {
            worker_counts.push(count);
        }
    }
    assert_eq!(coord_counts, vec![1], "coordinator must hash its image exactly once");
    assert!(
        worker_counts.len() >= 2,
        "expected >= 2 worker processes for 2 observers, got {worker_counts:?}"
    );
    assert!(
        worker_counts.iter().all(|&c| c == 0),
        "every migrate survey worker must accept the coordinator hint (0 local hashes), got {worker_counts:?}"
    );
}

/// WP-482 item A (F6): a `migrate survey` run whose workers execute a
/// different binary (or one replaced on disk) is refused with the exact
/// `OtherTool` diagnostic ("migrate survey: workers ran another slip binary").
/// Kills removing the `Stale::Tool => Err(MapGateError::OtherTool { .. })` gate.
#[test]
fn wp482_different_worker_binary_is_refused_with_diagnostic() {
    let t = KeyTree::new("wp482-other-worker-refused", &["a"]);
    let store = t.store("store");
    let other_bin = t.root.join("slip_other");
    let mut other_bytes = fs::read(slip_bin()).unwrap();
    other_bytes.extend_from_slice(b"\0wp482-different-worker");
    executable::write_executable(&other_bin, &other_bytes).unwrap();

    // Also exercise atomic replacement at a live path while the original inode
    // stays pinned (binary replaced on disk mid-run).
    let live_bin = t.root.join("slip_live");
    executable::copy_executable(&slip_bin(), &live_bin).unwrap();
    let _pinned = fs::File::open(&live_bin).unwrap();
    fs::rename(&other_bin, &live_bin).unwrap();

    let raw_args = t.args(&store, &[]);
    let inv = slip_cli::args::parse(&raw_args).expect("parse survey args");
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = slip_cli::commands::dispatch_with_worker_program(inv, live_bin, &mut out, &mut err);
    let stderr = String::from_utf8_lossy(&err);
    assert_eq!(
        code,
        std::process::ExitCode::from(slip_cli::status::INPUT),
        "expected INPUT refusal, got {code:?}; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("migrate survey: workers ran another slip binary"),
        "expected OtherTool diagnostic, got:\n{stderr}"
    );
    assert!(
        stderr.contains("was made by another image"),
        "expected image mismatch detail, got:\n{stderr}"
    );
}

/// The survey of a closed plan gives the stay set that `migrate run` acts on:
/// a class that is only placed is no S2 seed if the run sees every unit, and it is
/// one in an open world and with `--only`.
#[test]
fn wp780_the_survey_of_a_closed_plan_counts_no_seed_for_a_class_that_is_only_placed() {
    let root = test_root("wp780-closed-survey");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        src.join("h.h"),
        "#pragma once\nnamespace legacy {\nstruct Rec { char buf[64]; };\nstruct Ent { int k; Ent(int v) : k(v) {}\n\
         void *operator new(decltype(sizeof 0), Rec &r) noexcept { return r.buf; }\n\
         void operator delete(void *, Rec &) noexcept {}\n\
         private: void *operator new(decltype(sizeof 0)); void operator delete(void *); };\n}\n",
    )
    .unwrap();
    for (file, name) in [("u.cpp", "u"), ("w.cpp", "w")] {
        let text = format!(
            "#include \"h.h\"\nvoid {name}(legacy::Rec &r) {{ new (r) legacy::Ent(1); }}\n"
        );
        fs::write(src.join(file), text).unwrap();
    }
    let db = write_cdb(&src, &["u.cpp", "w.cpp"]);
    for (world, only, seeds) in [
        (&["--closed-world"][..], &[][..], 0),
        (&["--closed-world"], &["--only", "u.cpp"], 1),
        (&["--open-world"], &[], 1),
    ] {
        let store = root.join(format!("store{}{}", world.concat(), only.len()));
        let mut args: Vec<OsString> = vec!["plan".into(), "--db".into(), db.clone().into()];
        args.extend(world.iter().map(OsString::from));
        args.extend(["--store".into(), store.clone().into()]);
        let (code, out, err) = run_slip(&args);
        assert_eq!(code, 0, "{out}{err}");
        let id = out
            .split(|c: char| !c.is_ascii_hexdigit())
            .find(|word| word.len() == 64)
            .unwrap_or_else(|| panic!("no plan id: {out}"));
        let mut args: Vec<OsString> =
            ["migrate", "survey", "--plan", id, "--from", "legacy", "--to", "acme"]
                .map(OsString::from)
                .to_vec();
        args.extend(["--owned".into(), src.clone().into(), "--store".into(), store.into()]);
        args.extend(only.iter().map(OsString::from));
        let (code, out, err) = run_slip(&args);
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.contains(&format!("S2 declared_only: {seeds}\n")), "{world:?} {only:?}: {out}");
    }
}
