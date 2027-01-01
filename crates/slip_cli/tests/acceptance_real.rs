//! The regression suite of small programs (`tests/acceptance/real/README.md`,
//! `spec/landed/harness/WP-1124.md`). Each directory of `cases/` is one test, and its row in
//! `expected.tsv` says how `slip migrate run` ends on it. A program that publishes goes
//! on publishing. A program that gets better turns its test red too, until its row says so.
//!
//! The front end that `slip` uses is the only judge: no compiler is started.
#![forbid(unsafe_code)]

#[path = "acceptance_real/listed.rs"]
mod listed;
#[path = "../../../tests/common/oracle.rs"]
#[allow(dead_code, reason = "proc.rs refuses the oracle's program through it")]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "acceptance_real/ratchet.rs"]
mod ratchet;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;
#[path = "acceptance_real/table.rs"]
mod table;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ratchet::End;
use slip_model::json::{self, Value};
use table::Row;

/// A directory that holds `boost/`, for a run by hand on a host without the package.
const BOOST: &str = "SLIP_ACCEPTANCE_BOOST";

fn suite() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/acceptance/real")
}

/// How a test ended that did not fail.
enum Done {
    Passed,
    /// What the host lacks.
    Skipped(String),
}

enum Test {
    Case(Row),
    /// A check of the table or of the rule itself.
    Check(fn() -> Result<(), String>),
}

fn main() -> ExitCode {
    let text = fs::read_to_string(suite().join("expected.tsv")).unwrap();
    let rows = table::parse(&text).unwrap_or_else(|why| panic!("expected.tsv: {why}"));
    let mut tests = vec![("suite::rows_and_directories_agree".to_owned(), Test::Check(agree))];
    for (name, check) in ratchet::CHECKS {
        tests.push((format!("suite::{name}"), Test::Check(check)));
    }
    for row in rows {
        tests.push((format!("case::{}", row.id), Test::Case(row)));
    }
    listed::main(tests, |(_, test)| match test {
        Test::Case(row) => run_case(row),
        Test::Check(check) => check().map(|()| Done::Passed),
    })
}

/// Each directory has one row and each row a directory, and there is at least one case.
fn agree() -> Result<(), String> {
    let text = fs::read_to_string(suite().join("expected.tsv")).unwrap();
    let rows: Vec<_> = table::parse(&text)?.into_iter().map(|row| row.id).collect();
    let cases = fs::read_dir(suite().join("cases")).unwrap();
    let dirs: Vec<_> =
        cases.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    table::agree(&rows, &dirs)
}

/// The directory to search for a header that the row needs, or what is missing.
fn needed(row: &Row) -> Result<Option<OsString>, String> {
    match row.needs.as_deref() {
        None => Ok(None),
        Some("boost") => {
            let given = std::env::var_os(BOOST).filter(|dir| !dir.is_empty());
            let dir = given.clone().unwrap_or_else(|| "/usr/include".into());
            if Path::new(&dir).join("boost/version.hpp").is_file() {
                Ok(given)
            } else {
                Err("boost".to_owned())
            }
        }
        Some(other) => panic!("{}: no rule for the need `{other}`", row.id),
    }
}

fn run_case(row: &Row) -> Result<Done, String> {
    let include = match needed(row) {
        Ok(include) => include,
        Err(what) => return Ok(Done::Skipped(what)),
    };
    let case = suite().join("cases").join(&row.id);
    let root = scratch::Scratch::in_test_root_or_temp(&format!("acceptance-{}", row.id))
        .unwrap()
        .canonicalized()
        .unwrap();
    copy(&case, &root);
    let end = migrate(row, &root, include.as_ref());
    ratchet::judge(&row.expected, &end).map(|()| Done::Passed)
}

fn copy(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            fs::create_dir(&to).unwrap();
            copy(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), &to).unwrap();
        }
    }
}

/// Every `.cpp` file of `src/` is a unit of the database.
fn database(row: &Row, root: &Path, include: Option<&OsString>) -> PathBuf {
    let text = |path: PathBuf| Value::Str(path.into_os_string().into_string().unwrap());
    let word = |word: &str| Value::Str(word.to_owned());
    let mut units: Vec<_> =
        fs::read_dir(root.join("src")).unwrap().map(|entry| entry.unwrap().path()).collect();
    units.retain(|path| path.extension().is_some_and(|kind| kind == "cpp"));
    units.sort();
    assert!(!units.is_empty(), "{}: no unit in src/", row.id);
    let entry = |unit: PathBuf| {
        let mut arguments = vec![word("g++"), word(&format!("-std={}", row.standard))];
        arguments.push(word(&format!("-I{}", root.join("ro").display())));
        arguments.extend(row.flags.iter().map(|flag| word(flag)));
        arguments.extend(include.iter().map(|dir| word(&format!("-I{}", dir.display()))));
        arguments.extend([word("-c"), text(unit.clone())]);
        Value::Object(vec![
            ("directory".to_owned(), text(root.to_owned())),
            ("file".to_owned(), text(unit)),
            ("arguments".to_owned(), Value::Array(arguments)),
        ])
    };
    let db = root.join("compile_commands.json");
    let units = Value::Array(units.into_iter().map(entry).collect());
    fs::write(&db, json::write_pretty(&units).unwrap()).unwrap();
    db
}

fn migrate(row: &Row, root: &Path, include: Option<&OsString>) -> End {
    let db = database(row, root, include);
    let src = root.join("src");
    let mut slip = proc::program(env!("CARGO_BIN_EXE_slip"));
    for switch in ["SLIP_REQUAL_CENSUS", "SLIP_MUT_ADL", "SLIP_TRIAL_REACH_HOLDS"] {
        slip.env_remove(switch);
    }
    slip.env("SLIP_HARNESS", "1").args(["migrate", "run", "--from", "legacy", "--to", "acme"]);
    slip.args(["--placement-assumptions", "--judged-control", "--outcome-digest", "only"]);
    slip.args(["--unlisted-readonly", "-j", "1", "--judge-rounds", &row.rounds.to_string()]);
    if root.join("policy").is_file() {
        slip.arg("--steps").arg(root.join("policy"));
    }
    slip.arg("--db").arg(db).arg("--relative-to").arg(root);
    slip.arg("--owned").arg(&src).arg("--unobserved").arg(&src);
    for (option, file) in [
        ("--store", "store"),
        ("--patch", "final.patch"),
        ("--vfs", "vfs.json"),
        ("--declared", "declared"),
        ("--rounds-dir", "rounds"),
        ("--summary", "summary.json"),
    ] {
        slip.arg(option).arg(root.join(file));
    }
    let out = slip.output().unwrap();
    let patch = fs::read(root.join("final.patch")).unwrap_or_default();
    match out.status.code() {
        Some(0) if patch.is_empty() => End::Nothing,
        Some(0) => End::Published,
        Some(1) if root.join("rounds/conflicts.json").is_file() => {
            let list = fs::read(root.join("rounds/conflicts.json")).unwrap();
            first_item(&json::parse(&list).unwrap())
        }
        code => {
            let said = String::from_utf8_lossy(&out.stderr);
            End::Other(format!("exit status {code:?}, no list: {said}"))
        }
    }
}

/// The first item of `conflicts.json`, in the words of `conflicts.txt`.
fn first_item(list: &Value) -> End {
    let Some(item) = list.get("items").and_then(Value::as_array).and_then(<[Value]>::first) else {
        return End::Other("a list without an item".to_owned());
    };
    let word = |key| item.get(key).and_then(Value::as_str).unwrap_or("?");
    let steps = item.get("resolutions").and_then(Value::as_array).unwrap_or_default();
    End::List {
        item: format!("{} {} ({})", word("label"), word("class"), word("kind")),
        step: steps
            .first()
            .map(|step| step.get("step").and_then(Value::as_str).unwrap_or("?").to_owned()),
    }
}
