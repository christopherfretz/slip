//! Review probes (round 2): checked A5 rediscovery beside a command that Kiln diagnoses.
use std::path::Path;

use super::{Value, fs, get_str, json, oracle, os, run_slip_env, test_root};

fn zz_write_commands<'a>(
    root: &Path,
    db: &Path,
    configurations: impl IntoIterator<Item = (&'a Path, Option<&'a str>)>,
) {
    let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let commands = configurations.into_iter().map(|(file, flag)| {
        let file = file.to_string_lossy().into_owned();
        let arguments = [compiler.clone(), "-std=c++17".to_owned(), "-c".to_owned()]
            .into_iter()
            .chain(flag.map(str::to_owned))
            .chain([file.clone()])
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

/// Same database as `check_rediscovered_arm(false)` plus one command whose TU Kiln
/// diagnoses (no placement evidence). `rediscover` = false drops the fallback include
/// from edit.cpp, so no command needs the checked rediscovery and recheck passes.
fn zz_run(label: &str, rediscover: bool) -> (i32, String, Option<Value>) {
    let root = test_root(&format!("zz-r2-{label}"));
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let edit = src.join("edit.cpp");
    let other = src.join("other.cpp");
    let broken = src.join("broken.cpp");
    fs::write(
        src.join("fallback.h"),
        "#define BASE 10\n#ifndef F\n#define F BASE\n#endif\n\
         static int fallback() {\n#ifndef LIVE\n  return 1;\n#else\n  return F;\n#endif\n}\n",
    )
    .unwrap();
    let include = if rediscover { "#include \"fallback.h\"\n" } else { "" };
    fs::write(
        &edit,
        format!(
            "{include}namespace legacy {{\nint move() {{ return 1; }}\n\
             int stay() {{ return 2; }}\n}}\nint main() {{ return legacy::move() + legacy::stay() - 3; }}\n"
        ),
    )
    .unwrap();
    fs::write(
        &other,
        "#ifndef WP217_SEED\n#define WP217_SEED 11\n#endif\nint count = WP217_SEED;\n\
         #ifdef WP217_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n\
         #define WRAP }\nWRAP\n#endif\nnamespace legacy {\nint seed() { return 4; }\n\
         int fixed() { return 5; }\n}\n#include \"fallback.h\"\n\
         int other() { return legacy::seed() + legacy::fixed(); }\n",
    )
    .unwrap();
    // A TU Kiln diagnoses: it has no placement evidence in any pass.
    fs::write(&broken, "int broken() { return not_declared_anywhere; }\n").unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::stay()\nstay legacy::fixed()\n").unwrap();
    let db = root.join("compile_commands.json");
    zz_write_commands(
        &src,
        &db,
        [(edit.as_path(), None), (other.as_path(), Some("-ULIVE")), (broken.as_path(), None)],
    );
    let summary = root.join("summary.json");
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
    for (name, path) in [
        ("--db", &db),
        ("--owned", &src),
        ("--policy", &policy),
        ("--store", &root.join("store")),
        ("--summary", &summary),
        ("--patch", &root.join("change.patch")),
        ("--vfs", &root.join("vfs.json")),
    ] {
        args.extend([name.into(), path.as_os_str().to_owned()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    eprintln!("[{label}] exit={code}\nstdout:\n{out}\nstderr:\n{err}");
    let report = fs::read(&summary).ok().and_then(|b| json::parse(&b).ok());
    if let Some(r) = &report {
        eprintln!("[{label}] plan_state={:?}", get_str(r, "plan_state"));
    }
    (code, err, report)
}

/// Expected: a diagnosed command elsewhere in the database is handled the same way
/// whether or not some other command needed the checked A5 rediscovery. The run must
/// not stop with "missing or changed placement evidence ... during rediscovery" only
/// because the rediscovery found a new A6 arm.
#[test]
fn zz_r2_diagnosed_command_beside_rediscovery_does_not_stop_the_run() {
    let (control_code, control_err, _) = zz_run("control", false);
    let (code, err, _) = zz_run("rediscover", true);
    assert!(
        !err.contains("during rediscovery"),
        "the rediscovery recheck stopped the run (control exit {control_code}, this exit {code}):\n{err}\n--- control stderr:\n{control_err}"
    );
    assert_eq!(code, control_code, "control and rediscovery runs end differently:\n{err}");
}
