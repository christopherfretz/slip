//! Review probe: a closed-world `--site-ladders` run whose survey used
//! placement assumptions (the qualified lane has no cover records).
use std::path::Path;

use super::{Value, fs, json, oracle, os, run_slip_env, test_root};

fn write_commands(root: &Path, db: &Path, files: &[&Path]) {
    let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let commands = files.iter().map(|file| {
        let file = file.to_string_lossy().into_owned();
        let arguments = [compiler.clone(), "-std=c++17".to_owned(), "-c".to_owned(), file.clone()]
            .into_iter()
            .map(Value::Str)
            .collect();
        Value::Object(vec![
            ("directory".into(), Value::Str(root.to_string_lossy().into_owned())),
            ("file".into(), Value::Str(file)),
            ("arguments".into(), Value::Array(arguments)),
        ])
    });
    fs::write(db, json::write_pretty(&Value::Array(commands.collect())).unwrap()).unwrap();
}

/// Returns (status, stderr, patch).
pub(super) fn closed_ladder_run(label: &str, extra: &[&str]) -> (i32, String, String) {
    closed_ladder_run_with(label, extra, "").0
}

/// The conditional variant is wp217's `placement_a6_rechecks_the_qualified_member_facts`
/// fixture; its survey runs the qualified lane (round 1 << 61).
pub(super) fn closed_ladder_run_with(
    label: &str,
    extra: &[&str],
    conditional: &str,
) -> ((i32, String, String), bool) {
    let root = test_root(label);
    let header = root.join("placement.h");
    let first = root.join("first.cpp");
    let second = root.join("second.cpp");
    let policy = root.join("policy");
    let db = root.join("compile_commands.json");
    let store = root.join("store");
    let summary = root.join("summary.json");
    let patch = root.join("change.patch");
    let vfs = root.join("vfs.json");
    fs::write(
        &header,
        "#ifdef A6_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n#define WRAP }\nWRAP\n#endif\n\
         namespace legacy {\ninline int move() { return 1; }\n"
            .to_owned()
            + conditional
            + "namespace {\nint stay() { return 2; }\nint other() { return 3; }\n}\n}\n",
    )
    .unwrap();
    for (name, source) in [("first", &first), ("second", &second)] {
        fs::write(
            source,
            format!(
                "#include \"placement.h\"\nint {name}() {{ return legacy::move() + legacy::stay() + legacy::other(); }}\n"
            ),
        )
        .unwrap();
    }
    let mut stays = "stay legacy::(anonymous namespace)::stay()\n".to_owned();
    if !conditional.is_empty() {
        stays.push_str("stay legacy::guarded()\nstay legacy::later_hold()\n");
    }
    fs::write(&policy, stays).unwrap();
    write_commands(&root, &db, &[&first, &second]);
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--closed-world",
        "--placement-assumptions",
    ]);
    for (flag, path) in [
        ("--db", db.as_path()),
        ("--owned", root.as_ref()),
        ("--policy", policy.as_path()),
        ("--store", store.as_path()),
        ("--summary", summary.as_path()),
        ("--patch", patch.as_path()),
        ("--vfs", vfs.as_path()),
    ] {
        args.extend([flag.into(), path.as_os_str().to_owned()]);
    }
    args.extend(os(extra));
    let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
    eprintln!("[{label}] status={status}\nstdout:\n{stdout}\nstderr:\n{stderr}");
    let patch = fs::read_to_string(patch).unwrap_or_default();
    eprintln!("[{label}] patch:\n{patch}");
    let qualified = fs::read_dir(store.join("runs"))
        .into_iter()
        .flatten()
        .flat_map(|d| fs::read_dir(d.unwrap().path()).unwrap())
        .any(|f| f.unwrap().file_name().to_string_lossy().starts_with("map.2305843009213693952."));
    eprintln!("[{label}] qualified survey lane used: {qualified}");
    ((status, stderr, patch), qualified)
}

#[test]
fn zz_review_314_closed_world_placement_plain() {
    let (status, _, patch) = closed_ladder_run("zz314-plain", &[]);
    assert_eq!(status, 0);
    assert!(patch.contains("acme::move()"), "{patch}");
}

#[test]
fn zz_review_314_closed_world_placement_site_ladders() {
    let (status, stderr, patch) = closed_ladder_run("zz314-ladders", &["--site-ladders"]);
    assert_eq!(status, 0, "{stderr}");
    assert!(patch.contains("acme::move()"), "{patch}");
}

const CONDITIONAL: &str = "#if 1\ninline int together() { return 4; }\n\
    inline int guarded() { return 5; }\n#endif\ninline int later_hold() { return 6; }\n";

#[test]
fn zz_review_314_qualified_plain() {
    let ((status, stderr, patch), qualified) = closed_ladder_run_with("zz314-qplain", &[], CONDITIONAL);
    assert!(qualified);
    assert_eq!(status, 0, "{stderr}");
    assert!(patch.contains("acme::move()"), "{patch}");
}

#[test]
fn zz_review_314_qualified_site_ladders() {
    let ((status, stderr, patch), qualified) =
        closed_ladder_run_with("zz314-qladders", &["--site-ladders"], CONDITIONAL);
    assert!(qualified);
    // The base (e7d50edcd) exits 0 here (base_verified, empty patch). The head
    // fails: "declared: ...: cover records are missing from the round-0 shard".
    assert_eq!(status, 0, "{stderr}");
    let _ = patch;
}
