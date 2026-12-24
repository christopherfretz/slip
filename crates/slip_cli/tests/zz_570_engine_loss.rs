//! A judged run whose pre-image workers are lost has every command selected, so it
//! passes the selection check and must stop at the engine's own check that
//! every reader has a pre-image. This is the way that still reaches it.
#![forbid(unsafe_code)]

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;

use slip_cli::args::{self, Invocation};
use slip_model::json::{self, Value};
use std::env;
use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let Ok(mode) = env::var("ZZ570_LOSS") {
        // The map of the unruled pre-image is the one worker without a survey
        // rule, a plan basis or a verify directory.
        if mode == "pre"
            && let Ok(Invocation::Worker(a)) = args::parse(&args)
            && a.survey_from.is_none()
            && a.migrate_basis.is_none()
            && a.verify_diagnostics_dir.is_none()
        {
            return ExitCode::FAILURE;
        }
        let code = slip_cli::run(&args, &mut std::io::stdout().lock(), &mut std::io::stderr());
        return slip_exec::signals::finish(code);
    }
    for mode in ["none", "pre"] {
        if args.iter().any(|a| a == "--list") {
            println!("zz_570_engine_{mode}: test");
        } else if !args.iter().any(|a| a == "--ignored") {
            check(mode);
            println!("test zz_570_engine_{mode} ... ok");
        }
    }
    ExitCode::SUCCESS
}

fn check(mode: &str) {
    let root =
        scratch::Scratch::in_test_root_or_temp("zz570-loss").unwrap().canonicalized().unwrap();
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("m.cpp"), "namespace legacy { int k() { return 7; } }\n").unwrap();
    fs::write(src.join("b.cpp"), "int g() { return 0; }\n").unwrap();
    let cc = oracle::oracle().as_command_word().display();
    let dir = src.display();
    let db = ["m.cpp", "b.cpp"].map(|file| {
        format!(r#"{{"directory":"{dir}","file":"{dir}/{file}","arguments":["{cc}","-std=c++23","-c","{dir}/{file}"]}}"#)
    });
    fs::write(src.join("compile_commands.json"), format!("[{}]", db.join(","))).unwrap();
    let output = proc::program(env::current_exe().unwrap())
        .env("SLIP_HARNESS", "1")
        .env("ZZ570_LOSS", mode)
        .args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1", "--judged-control"])
        .arg("--db")
        .arg(src.join("compile_commands.json"))
        .arg("--owned")
        .arg(&src)
        .arg("--store")
        .arg(root.join("store"))
        .arg("--summary")
        .arg(root.join("summary"))
        .arg("--patch")
        .arg(root.join("patch"))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    let result = json::parse(&fs::read(root.join("summary")).unwrap()).unwrap();
    let stop = result.get("stop_reason").and_then(Value::as_str);
    let patch = fs::read_to_string(root.join("patch")).unwrap();
    if mode == "none" {
        assert_eq!(stop, Some("refusal_free"), "{stdout}");
        assert!(!patch.is_empty());
        return;
    }
    assert_eq!(stop, Some("incomplete_verification"), "{stdout}");
    assert!(patch.is_empty(), "{patch}");
    assert!(
        stdout.contains("judged control: incomplete_verification, 0 judgment(s)\n"),
        "{stdout}"
    );
    assert!(stdout.contains("no image: incomplete_verification\n"), "{stdout}");
}
