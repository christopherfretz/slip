//! Re-exec the coordinator and workers in one test build of the real CLI.
//! Only this executable needs the census fault. The shipped binary has no hook.
#![forbid(unsafe_code)]

#[allow(dead_code, unused_imports, reason = "this target does not run the library's unit tests")]
#[path = "../src/lib.rs"]
mod app;
// The library modules address their siblings via crate:: paths.
use app::{
    args, case_scratch, census, commands, declare, enumerate, image, locate, migrate_run,
    migrate_survey, negatives, ownership_fold, run, skipped_includes, status, survey_key, symbols,
    transform, units, verify_cmd, verify_diagnostics, verify_job, verify_sites, version_line,
    worker,
};

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::{env, fs, process::ExitCode};

const NAME: &str = "wp495_census_mismatch_returns_internal_without_publication";

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if env::var_os("WP495_DROP_APPLIED").is_some() {
        let code = run(&args, &mut std::io::stdout().lock(), &mut std::io::stderr());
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

fn check() {
    let root = case_scratch::Scratch::in_test_root_or_temp("wp495-status")
        .unwrap()
        .canonicalized()
        .unwrap();
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("m.cpp"), "namespace legacy{int x,y;} namespace legacy{int z;}\n").unwrap();
    fs::write(root.join("policy"), "stay legacy::x\n").unwrap();
    let cc = oracle::oracle().as_command_word().display();
    let dir = src.display();
    let db = format!(
        r#"[{{"directory":"{dir}","file":"{dir}/m.cpp","arguments":["{cc}","-std=c++20","-c","{dir}/m.cpp"]}}]"#
    );
    fs::write(root.join("compile_commands.json"), db).unwrap();
    let output = proc::program(env::current_exe().unwrap())
        .env("SLIP_HARNESS", "1")
        .env("WP495_DROP_APPLIED", "1")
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
            "--judge-rounds",
            "10",
            "--quiet",
        ])
        .arg("--db")
        .arg(root.join("compile_commands.json"))
        .arg("--policy")
        .arg(root.join("policy"))
        .arg("--owned")
        .arg(&src)
        .arg("--store")
        .arg(root.join("store"))
        .arg("--summary")
        .arg(root.join("summary.json"))
        .arg("--rounds-dir")
        .arg(root.join("rounds"))
        .arg("--patch")
        .arg(root.join("final.patch"))
        .arg("--vfs")
        .arg(root.join("vfs.json"))
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(70), "{stderr}");
    assert!(stderr.starts_with("slip: migrate run: internal error: 1 reported movers, 0 moved by image, 2 stayers, 3 owned"), "{stderr}");
    // WP-509 records each attempted judgment before the census gate.
    // It may leave that evidence, but no completed round or final image.
    // WP-1009: beside it are the log of the run, which has the error, and its times.
    let rounds = root.join("rounds");
    let first = 1_u64 << 63;
    let path = rounds.join(format!("site-ladders-{first}.json"));
    let mut files: Vec<_> =
        fs::read_dir(&rounds).unwrap().map(|entry| entry.unwrap().path()).collect();
    files.sort();
    let (log, times) = (rounds.join("run.log"), rounds.join("run-times.json"));
    assert_eq!(files, [times.clone(), log.clone(), path.clone()]);
    let log = fs::read_to_string(log).unwrap();
    let times = slip_model::json::parse(&fs::read(times).unwrap()).unwrap();
    let step = times.get("last_step").unwrap().as_str().unwrap();
    assert_eq!(times.get("end").unwrap().as_str(), Some("failure"));
    let error = "failed: migrate run: internal error: 1 reported movers, 0 moved by image";
    assert!(log.contains(&format!("slip: [{step}] {error}")), "{log}");
    let end = log.lines().rev().nth(1).unwrap();
    assert!(end[9..].starts_with(&format!("slip: [{step}] failed: ")), "{log}");
    let attempt = slip_model::json::parse(&fs::read(path).unwrap()).unwrap();
    assert_eq!(attempt.get("map_round").unwrap().as_u64(), Some(1));
    assert_eq!(attempt.get("verify_round").unwrap().as_u64(), Some(first));
    let ladder = attempt.get("site_ladders").unwrap();
    let previous = ladder.get("ledger").unwrap().get("previous").unwrap();
    assert_eq!(previous.get("verify_round").unwrap().as_u64(), Some(first));
    for record in [&attempt, ladder] {
        assert!(record.get("publication").is_none());
        assert!(record.get("stayer_census").is_none());
    }
    for name in ["summary.json", "final.patch", "vfs.json"] {
        assert!(!root.join(name).exists(), "published {name}");
    }
}
