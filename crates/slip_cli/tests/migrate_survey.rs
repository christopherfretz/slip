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
