//! Review probes for WP-382 (the macro line): the round records carry the
//! macro line end to end, not only the run summary.
//!
//! - `zz_macro_pin_none_reaches_the_round_record`: a refused macro site with
//!   `pin none` (a stayed function called through a macro body) is counted in
//!   every round record's and the summary's `macro_pin_none`, by class.
//! - `zz_round_record_tier1_edit`: an accepted edit written in a macro argument
//!   is a tier-1 edit in the round record, none at tier 2.

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

use std::ffi::OsString;
use std::fs;
use std::path::Path;

use slip_model::json::{self, Value};

fn slip_bin() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_slip"))
}

fn get_field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    let Value::Object(entries) = v else { return None };
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn get_u64(v: &Value, key: &str) -> Option<u64> {
    match get_field(v, key) {
        Some(Value::Int(n)) => u64::try_from(*n).ok(),
        _ => None,
    }
}

fn get_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    match get_field(v, key) {
        Some(Value::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn counts(items: &[(&str, i128)]) -> Value {
    Value::Object(items.iter().map(|(k, n)| ((*k).to_owned(), Value::Int(*n))).collect())
}

/// Runs `slip migrate run` (legacy -> acme, `stay legacy::s()`) over `a.cpp`
/// including `h.h`, and returns the summary.
fn migrate(name: &str, header: &str, source: &str) -> (case_scratch::Scratch, Value) {
    let root = case_scratch::Scratch::in_test_root_or_temp(&format!("slip-cli-zz-wp382-{name}"))
        .unwrap();
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("h.h"), header).unwrap();
    fs::write(src.join("a.cpp"), source).unwrap();
    let dir = src.to_string_lossy();
    let cc = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let db = src.join("compile_commands.json");
    fs::write(
        &db,
        format!(
            "[{{\"directory\": \"{dir}\", \"file\": \"{dir}/a.cpp\", \"arguments\": \
             [\"{cc}\", \"-std=c++20\", \"-I{dir}\", \"-c\", \"{dir}/a.cpp\"]}}]\n"
        ),
    )
    .unwrap();
    let policy = root.join("policy.txt");
    fs::write(&policy, "stay legacy::s()\n").unwrap();
    let summary = root.join("summary.json");
    let mut args: Vec<OsString> = ["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]
        .iter()
        .map(OsString::from)
        .collect();
    for (flag, path) in [
        ("--db", db.clone()),
        ("--owned", src.clone()),
        ("--policy", policy),
        ("--store", root.join("store")),
        ("--rounds-dir", root.join("rounds")),
        ("--summary", summary.clone()),
        ("--vfs", root.join("vfs.json")),
        ("--patch", root.join("p.patch")),
    ] {
        args.push(flag.into());
        args.push(path.into());
    }
    let mut cmd = proc::program(slip_bin());
    cmd.args(&args).env("SLIP_HARNESS", "1");
    let out = cmd.output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let summary = json::parse(&fs::read(summary).unwrap()).unwrap();
    (root, summary)
}

fn rounds_of(summary: &Value) -> &[Value] {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("no rounds") };
    rounds
}

#[test]
fn zz_macro_pin_none_reaches_the_round_record() {
    let (_root, summary) = migrate(
        "pin-none",
        "#pragma once\ninline namespace legacy {\ninline int s() { return 0; }\n}\n",
        "#include \"h.h\"\n#define CALL_S s()\nnamespace legacy {\n\
         inline int m() { return 1; }\n}\ninline int u() { return m() + CALL_S; }\n",
    );
    let rounds = rounds_of(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("pin_none"), "{summary:?}");
    assert_eq!(rounds.len(), 2, "{summary:?}");
    let by_reason = counts(&[("macro_body", 1)]);
    for (tag, record) in [("round 1", &rounds[0]), ("round 2", &rounds[1]), ("summary", &summary)]
    {
        assert_eq!(get_u64(record, "macro_pin_none"), Some(1), "{tag}: {summary:?}");
        assert_eq!(
            get_field(record, "macro_pin_none_by_reason"),
            Some(&by_reason),
            "{tag}: {summary:?}"
        );
        assert_eq!(get_u64(record, "macro_held"), Some(0), "{tag}: {summary:?}");
    }
}

#[test]
fn zz_round_record_tier1_edit() {
    let (_root, summary) = migrate(
        "tier1",
        "#pragma once\nnamespace legacy {\ninline int s() { return 0; }\n}\n",
        "#include \"h.h\"\n#define ID(x) x\nnamespace legacy {\nint m() { return 1; }\n}\n\
         int u() { return ID(legacy::m()) + legacy::s(); }\n",
    );
    let rounds = rounds_of(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let last = rounds.last().unwrap();
    for (tag, record) in [("last round", last), ("summary", &summary)] {
        assert_eq!(get_u64(record, "macro_edited_t1"), Some(1), "{tag}: {summary:?}");
        assert_eq!(get_u64(record, "macro_edited_t2"), Some(0), "{tag}: {summary:?}");
    }
}
