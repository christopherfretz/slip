//! Review 258d probes (not for merge): verdict parity of `xtask ci --step
//! test` against `SLIP_REQUIRE_ALL=1 cargo test --no-fail-fast -- --show-output`
//! with real cargo, with and without a runner variable (deferred mode).

#![cfg(unix)]

mod common;

use common::Fixture;
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use xtask::test_runner;

fn triple() -> String {
    test_runner::target_triple_with_env(&common::gate_fixture_env()).expect("host triple")
}

fn runner_var() -> String {
    test_runner::runner_env_var(&triple())
}

fn write(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn script(p: &Path, body: &str) {
    write(p, &format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}"));
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(p);
}

const PKG: &str = "[package]\nname = \"NAME\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

fn pkg(name: &str, extra: &str) -> String {
    format!("{}{extra}", PKG.replace("NAME", name))
}

/// Workspace at `repo` with `members` (name, files) and an optional config.
fn workspace(repo: &Path, members: &[(&str, Vec<(&str, String)>)], config: &str) {
    let names: Vec<String> = members.iter().map(|(n, _)| format!("\"{n}\"")).collect();
    write(
        &repo.join("Cargo.toml"),
        &format!(
            "[workspace]\nmembers = [\"xtask\", {0}]\ndefault-members = [{0}]\nresolver = \"2\"\n",
            names.join(", ")
        ),
    );
    write(&repo.join(".cargo/config.toml"), &format!("{config}[alias]\nxtask = \"run --quiet --package xtask --\"\n"));
    write(&repo.join("xtask/Cargo.toml"), "[package]\nname = \"xtask\"\nversion = \"0.1.0\"\nedition = \"2024\"\n");
    write(
        &repo.join("xtask/src/main.rs"),
        &format!(
            "fn main() {{ let s = std::process::Command::new({:?}).args(std::env::args_os().skip(1)).status().expect(\"xtask\"); std::process::exit(s.code().unwrap_or(1)); }}\n",
            env!("CARGO_BIN_EXE_xtask")
        ),
    );
    for (name, files) in members {
        for (rel, text) in files {
            write(&repo.join(name).join(rel), text);
        }
    }
}

struct Outcome {
    ref_ok: bool,
    gate_ok: bool,
    deferred: bool,
    plain: bool,
    gate_stdout: String,
    ref_stderr: String,
}

fn run_both(outer: &Path, repo: &Path, extra_env: &[(String, OsString)]) -> Outcome {
    run_both_stdin(outer, repo, extra_env, None)
}

fn run_both_stdin(outer: &Path, repo: &Path, extra_env: &[(String, OsString)], stdin: Option<&[u8]>) -> Outcome {
    let cargo = std::env::var_os("CARGO").expect("CARGO");
    let home = outer.join("home");
    let cargo_home = outer.join("cargo_home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&cargo_home).unwrap();
    let mut base = common::gate_fixture_env();
    common::set_fixture_env(&mut base, "CARGO", &cargo);
    common::set_fixture_env(&mut base, "HOME", &home);
    common::set_fixture_env(&mut base, "CARGO_HOME", &cargo_home);
    common::set_fixture_env(&mut base, "CARGO_TARGET_DIR", repo.join("target"));
    common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", outer);
    for (k, v) in extra_env {
        common::set_fixture_env(&mut base, k, v);
    }
    let mut ref_env = base.clone();
    common::set_fixture_env(&mut ref_env, "SLIP_REQUIRE_ALL", "1");
    let r = feed(Command::new(&cargo)
        .args(["test", "--no-fail-fast", "--", "--show-output"])
        .current_dir(repo)
        .env_clear()
        .envs(ref_env), stdin);
    // The gate finds its repository from CARGO_MANIFEST_DIR's parent.
    common::set_fixture_env(&mut base, "CARGO_MANIFEST_DIR", repo.join("xtask"));
    let g = feed(Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["ci", "--step", "test"])
        .current_dir(repo)
        .env_clear()
        .envs(base), stdin);
    let gate_stdout = String::from_utf8_lossy(&g.stdout).into_owned()
        + "\n--- gate stderr ---\n"
        + &String::from_utf8_lossy(&g.stderr);
    Outcome {
        ref_ok: r.status.success(),
        gate_ok: g.status.success() && gate_stdout.contains("ci: ok\n"),
        deferred: gate_stdout.contains("test: running "),
        plain: gate_stdout.contains("note: running through cargo, serially"),
        gate_stdout,
        ref_stderr: String::from_utf8_lossy(&r.stderr).into_owned(),
    }
}

fn capped_run() -> Option<PathBuf> {
    let root = std::env::var_os("SLIP_WORKSPACE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/AgentWork/slip-helper"));
    let p = root.join("scripts/capped-run.sh");
    p.is_file().then_some(p)
}


fn feed(cmd: &mut Command, stdin: Option<&[u8]>) -> std::process::Output {
    use std::io::Write as _;
    use std::process::Stdio;
    match stdin {
        None => cmd.output().unwrap(),
        Some(bytes) => {
            let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            let mut si = child.stdin.take().unwrap();
            let data = bytes.to_vec();
            let h = std::thread::spawn(move || { let _ = si.write_all(&data); });
            let out = child.wait_with_output().unwrap();
            let _ = h.join();
            out
        }
    }
}

fn report(label: &str, o: &Outcome) {
    eprintln!(
        "[{label}] ref_ok={} gate_ok={} deferred={} plain={}\n--- ref stderr ---\n{}\n--- gate ---\n{}",
        o.ref_ok, o.gate_ok, o.deferred, o.plain, o.ref_stderr, o.gate_stdout
    );
}

/// A doc test (run in place by cargo during B, after every test binary was
/// postponed) removes the files under the gate's `records/` directory, which
/// sits at a predictable place under `SLIP_TEST_ROOT`. `cargo test` fails (the
/// unit test panics); the gate finds no records, and a missing member of `E`
/// is allowed ("cargo ran it in place"), so it reports `ok`.
#[test]
fn zz_review258d_lost_record_reads_green() {
    let f = Fixture::empty("zz258d-lostrec");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("ws");
    let lib = "/// ```\n\
/// let root = std::path::PathBuf::from(ROOT_LIT);\n\
/// for e in std::fs::read_dir(&root).unwrap().flatten() {\n\
///     let n = e.file_name().into_string().unwrap_or_default();\n\
///     if n.starts_with(\"xtask-ci-out-\") {\n\
///         if let Ok(rd) = std::fs::read_dir(e.path().join(\"records\")) {\n\
///             for r in rd.flatten() { let _ = std::fs::remove_file(r.path()); }\n\
///         }\n\
///     }\n\
/// }\n\
/// ```\n\
pub fn f() {}\n\
#[test]\nfn bad() { panic!(\"fails\") }\n".replace("ROOT_LIT", &format!("{:?}", outer.display().to_string()));
    workspace(&repo, &[("p", vec![("Cargo.toml", pkg("p", "")), ("src/lib.rs", lib)])], "");
    let o = run_both(&outer, &repo, &[]);
    report("lost-record", &o);
    assert!(!o.ref_ok, "reference must fail");
    assert_eq!(o.gate_ok, o.ref_ok, "verdict parity broken: a lost record reads green");
}

/// stdin: cargo (and the plain mode) pass the gate's stdin to the test; the
/// replay passes /dev/null (R3). With data on the gate's stdin, a test that
/// requires an empty stdin fails under `cargo test` and passes in the replay.
#[test]
fn zz_review258d_stdin_parity() {
    let f = Fixture::empty("zz258d-stdin");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("ws");
    let lib = "#[test]\nfn empty_stdin() { use std::io::Read; let mut s = String::new(); std::io::stdin().read_to_string(&mut s).unwrap(); assert!(s.is_empty(), \"stdin held {s:?}\"); }\n";
    workspace(&repo, &[("p", vec![("Cargo.toml", pkg("p", "")), ("src/lib.rs", lib.into())])], "");
    let o = run_both_stdin(&outer, &repo, &[], Some(b"data\n"));
    report("stdin", &o);
    assert_eq!(o.gate_ok, o.ref_ok, "verdict parity broken on stdin");
}

/// A whitespace-only runner variable for the host triple: cargo rejects it
/// (no program); the gate rewrites it to `P ci-run-test   `, which cargo accepts.
#[test]
fn zz_review258d_whitespace_only_runner_var() {
    let f = Fixture::empty("zz258d-wsrunner");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("ws");
    workspace(&repo, &[("p", vec![("Cargo.toml", pkg("p", "")), ("src/lib.rs", "#[test]\nfn ok() {}\n".into())])], "");
    for val in ["   ", "\t", "\u{a0}"] {
        let o = run_both(&outer, &repo, &[(runner_var(), OsString::from(val))]);
        report(&format!("ws-runner {val:?}"), &o);
        assert_eq!(o.gate_ok, o.ref_ok, "verdict parity broken for runner {val:?}");
    }
}

/// Signal deaths in the replay: a test binary killed by SIGABRT and one by
/// SIGKILL, run deferred with no runner and with an absolute pass-through
/// runner (a shell, which turns the death into exit 128+n).
#[test]
fn zz_review258d_signal_deaths_deferred() {
    let f = Fixture::empty("zz258d-signal");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("ws");
    workspace(
        &repo,
        &[
            ("a", vec![("Cargo.toml", pkg("a", "")), ("src/lib.rs", "#[test]\nfn ab() { std::process::abort() }\n".into())]),
            ("k", vec![("Cargo.toml", pkg("k", "")), ("src/lib.rs", String::new()), ("tests/t.rs", "#[test]\nfn k() { let id = std::process::id().to_string(); let _ = std::process::Command::new(\"kill\").args([\"-KILL\", &id]).status(); std::thread::sleep(std::time::Duration::from_secs(5)); }\n".into())]),
        ],
        "",
    );
    let pass = outer.join("abs/pass.sh");
    script(&pass, "\"$@\"\n");
    for (label, env) in [
        ("no-runner", vec![]),
        ("shell-runner", vec![(runner_var(), pass.clone().into_os_string())]),
    ] {
        let o = run_both(&outer, &repo, &env);
        report(label, &o);
        assert!(o.deferred, "{label}: must run deferred");
        assert!(!o.ref_ok, "{label}: reference must fail");
        assert_eq!(o.gate_ok, o.ref_ok, "{label}: verdict parity broken");
    }
}
