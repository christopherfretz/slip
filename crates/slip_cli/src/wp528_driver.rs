//! Re-exec the coordinator and workers in one test build of the real CLI.
//! Only this executable needs the admission fault. The shipped binary has no hook.
#![cfg(test)]
#![forbid(unsafe_code)]
#![allow(dead_code, unused_imports, reason = "this target does not run the library's unit tests")]

// The CLI modules use restricted visibility paths rooted at this crate.
use slip_cli::{status, version_line};

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

pub mod args;
pub mod commands;
pub mod declare;
mod enumerate;
pub mod image;
pub mod locate;
pub mod migrate_run;
pub mod migrate_survey;
pub mod negatives;
pub mod ownership_fold;
mod survey_key;
pub mod transform;
pub mod units;
pub mod verify_cmd;
mod verify_diagnostics;
pub mod verify_job;
pub mod worker;

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::{env, fs, process::ExitCode};

const NAME: &str = "wp528_pass_loop_rechecks_after_one_missing_opening";

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if env::var_os("WP528_OMIT_OPENING").is_some() {
        let code = match args::parse(&args).unwrap() {
            args::Invocation::Worker(w) => worker::main(&w),
            invocation => commands::dispatch(
                invocation,
                &mut std::io::stdout().lock(),
                &mut std::io::stderr(),
            ),
        };
        return slip_exec::signals::finish(code);
    }
    let selected = !args.iter().any(|a| a == "--ignored")
        && args
            .iter()
            .filter(|a| !a.as_encoded_bytes().starts_with(b"-"))
            .all(|filter| NAME.contains(filter.to_str().unwrap()));
    if args.iter().any(|a| a == "--list") {
        if selected {
            println!("{NAME}: test");
        }
        println!("\n{} tests, 0 benchmarks", u8::from(selected));
    } else if selected {
        check();
        println!(
            "test {NAME} ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"
        );
    }
    ExitCode::SUCCESS
}

use slip_model::json::{self, Value};

fn check() {
    let root = case_scratch::Scratch::in_test_root_or_temp("wp528-driver")
        .unwrap()
        .canonicalized()
        .unwrap();
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    // The generated use requires an import in a.h. That import provides
    // the old namespace needed by the directive pair in a different reader.
    for (name, text) in [
        (
            "a.h",
            "#pragma once\nnamespace legacy {\nstruct Lit { const char *S; };\nstruct X { int V; };\n}\n",
        ),
        ("g.inc", "static const legacy::Lit Names[] = {{\"a\"}, {\"b\"}};\n"),
        (
            "b.cpp",
            "#include \"a.h\"\n#include \"g.inc\"\nconst char *name(int i) { return Names[i].S; }\n",
        ),
        ("m.cpp", "#include \"a.h\"\nusing namespace legacy;\nint f() { X y{1}; return y.V; }\n"),
        ("other.cpp", "namespace legacy { int other() { return 7; } }\n"),
    ] {
        fs::write(src.join(name), text).unwrap();
    }
    let cc = oracle::oracle().as_command_word().display();
    let dir = src.display();
    let db = ["m.cpp", "b.cpp", "other.cpp"].map(|name| format!(
        r#"{{"directory":"{dir}","file":"{dir}/{name}","arguments":["{cc}","-std=c++20","-I{dir}","-c","{dir}/{name}"]}}"#
    )).join(",");
    fs::write(root.join("compile_commands.json"), format!("[{db}]")).unwrap();
    let output = proc::program(env::current_exe().unwrap())
        .env("SLIP_HARNESS", "1")
        .env("WP528_OMIT_OPENING", "1")
        .args([
            "migrate",
            "run",
            "--from",
            "legacy",
            "--to",
            "acme",
            "-j",
            "1",
            "--site-ladders",
            "--closed-world",
            "--placement-assumptions",
            "--judge-rounds",
            "12",
        ])
        .arg("--rebuilt")
        .arg(src.join("g.inc"))
        .arg("--db")
        .arg(root.join("compile_commands.json"))
        .arg("--owned")
        .arg(&src)
        .arg("--readonly")
        .arg(src.join("dep"))
        .arg("--store")
        .arg(root.join("store"))
        .arg("--summary")
        .arg(root.join("summary.json"))
        .arg("--relative-to")
        .arg(&src)
        .arg("--patch")
        .arg(root.join("final.patch"))
        .arg("--vfs")
        .arg(root.join("vfs.json"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    check_report(&summary);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    for write in [
        "using ::acme::Lit;",
        "using namespace legacy; using namespace ::acme;",
        "namespace acme { int other() { return 7; } }",
    ] {
        assert!(patch.lines().any(|l| l.starts_with('+') && l.contains(write)), "{patch}");
    }
}

fn rows<'a>(obj: &'a Value, key: &str) -> &'a [Value] {
    obj.get(key).and_then(Value::as_array).unwrap()
}

fn check_report(summary: &Value) {
    assert_eq!(summary.get("stop_reason").and_then(Value::as_str), Some("refusal_free"));
    assert_eq!(summary.get("pins_added").and_then(Value::as_u64), Some(0));
    let [round] = rows(summary, "rounds") else { panic!("expected a single map") };
    let report = round.get("site_ladders").unwrap();
    assert_eq!(report.get("scheduled_without_context").and_then(Value::as_u64), Some(1));
    let [alias, pair] = rows(report, "elements") else { panic!("expected an alias and a pair") };
    assert_eq!(alias.get("kind").and_then(Value::as_str), Some("old_spelling_alias"));
    assert_eq!(pair.get("kind").and_then(Value::as_str), Some("directive_pair"));
    let opening = std::slice::from_ref(alias.get("id").unwrap());
    assert_eq!(rows(pair, "birth_context"), opening);
    for element in [alias, pair] {
        assert_eq!(element.get("state").and_then(Value::as_str), Some("accepted"));
    }
    let passes = rows(report, "blame");
    let at = passes.iter().position(|p| !rows(p, "context_missing").is_empty()).unwrap();
    let missed = &passes[at];
    assert_eq!(missed.get("scheduled_without_context"), Some(&Value::Bool(true)));
    assert!(
        rows(missed, "context_missing")
            .iter()
            .any(|r| r.get("element") == pair.get("id") && rows(r, "missing") == opening)
    );
    assert!(rows(missed, "refutations").is_empty());
    let retry = &passes[at + 1];
    assert!(rows(retry, "context_missing").is_empty());
    assert_eq!(retry.get("overlay"), missed.get("overlay"));
    let number = |p: &Value| p.get("verify_round").and_then(Value::as_u64).unwrap();
    assert!(number(retry) > number(missed));
    let gate = round.get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty() && rows(gate, "missing").is_empty());
}
