//! Review 258c probes (not for merge): verdict parity of `xtask ci --step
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
    let r = Command::new(&cargo)
        .args(["test", "--no-fail-fast", "--", "--show-output"])
        .current_dir(repo)
        .env_clear()
        .envs(ref_env)
        .output()
        .unwrap();
    // The gate finds its repository from CARGO_MANIFEST_DIR's parent.
    common::set_fixture_env(&mut base, "CARGO_MANIFEST_DIR", repo.join("xtask"));
    let g = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["ci", "--step", "test"])
        .current_dir(repo)
        .env_clear()
        .envs(base)
        .output()
        .unwrap();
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

/// Q3 of the brief: every verdict-parity shape, with no runner and with an
/// absolute pass-through runner variable (deferred).
#[test]
fn zz_review258c_verdict_parity_matrix() {
    let f = Fixture::empty("zz258c-parity");
    let outer = f.root().canonicalize().unwrap();
    let pass_runner = outer.join("bin/pass.sh");
    script(&pass_runner, "exec \"$@\"\n");
    let fail_runner = outer.join("bin/fail3.sh");
    script(&fail_runner, "exit 3\n");
    let t = triple();
    let rv = runner_var();

    let lib_ok = "#[test]\nfn ok() {}\n".to_owned();
    let mut cases: Vec<(&str, Vec<(&str, Vec<(&str, String)>)>, String)> = vec![
        ("pass", vec![("a", vec![("Cargo.toml", pkg("a", "")), ("src/lib.rs", lib_ok.clone())])], String::new()),
        (
            "fail-unit",
            vec![("a", vec![("Cargo.toml", pkg("a", "")), ("src/lib.rs", "#[test]\nfn bad() { panic!(\"x\") }\n".into())])],
            String::new(),
        ),
        (
            "fail-doc",
            vec![(
                "a",
                vec![
                    ("Cargo.toml", pkg("a", "")),
                    ("src/lib.rs", "/// ```\n/// assert!(false);\n/// ```\npub fn f() {}\n#[test]\nfn ok() {}\n".into()),
                ],
            )],
            String::new(),
        ),
        (
            "link-fail-example",
            vec![(
                "a",
                vec![
                    ("Cargo.toml", pkg("a", "")),
                    ("src/lib.rs", lib_ok.clone()),
                    (
                        "examples/ex.rs",
                        "unsafe extern \"C\" { fn zz_review258c_missing_symbol(); }\nfn main() { unsafe { zz_review258c_missing_symbol() } }\n".into(),
                    ),
                ],
            )],
            String::new(),
        ),
        (
            "harness-false-exit1",
            vec![(
                "a",
                vec![
                    ("Cargo.toml", pkg("a", "[[test]]\nname = \"h\"\nharness = false\n")),
                    ("src/lib.rs", lib_ok.clone()),
                    ("tests/h.rs", "fn main() { std::process::exit(1) }\n".into()),
                ],
            )],
            String::new(),
        ),
        (
            "panic-before-print",
            vec![(
                "a",
                vec![
                    ("Cargo.toml", pkg("a", "[[test]]\nname = \"h\"\nharness = false\n")),
                    ("src/lib.rs", lib_ok.clone()),
                    ("tests/h.rs", "fn main() { panic!() }\n".into()),
                ],
            )],
            String::new(),
        ),
        (
            "sigabrt",
            vec![(
                "a",
                vec![
                    ("Cargo.toml", pkg("a", "[[test]]\nname = \"h\"\nharness = false\n")),
                    ("src/lib.rs", lib_ok.clone()),
                    ("tests/h.rs", "fn main() { std::process::abort() }\n".into()),
                ],
            )],
            String::new(),
        ),
        (
            "sigkill-self",
            vec![(
                "a",
                vec![
                    ("Cargo.toml", pkg("a", "")),
                    ("src/lib.rs", lib_ok.clone()),
                    (
                        "tests/k.rs",
                        "#[test]\nfn k() { let id = std::process::id().to_string(); let _ = std::process::Command::new(\"kill\").args([\"-KILL\", &id]).status(); std::thread::sleep(std::time::Duration::from_secs(5)); }\n".into(),
                    ),
                ],
            )],
            String::new(),
        ),
        (
            "stderr-only-pass",
            vec![(
                "a",
                vec![
                    ("Cargo.toml", pkg("a", "[[test]]\nname = \"h\"\nharness = false\n")),
                    ("src/lib.rs", "#[test]\nfn e() { eprintln!(\"only stderr\"); }\n".into()),
                    ("tests/h.rs", "fn main() { eprintln!(\"only stderr\"); }\n".into()),
                ],
            )],
            String::new(),
        ),
        (
            "stderr-only-fail",
            vec![(
                "a",
                vec![
                    ("Cargo.toml", pkg("a", "[[test]]\nname = \"h\"\nharness = false\n")),
                    ("src/lib.rs", lib_ok.clone()),
                    ("tests/h.rs", "fn main() { eprintln!(\"only stderr\"); std::process::exit(2) }\n".into()),
                ],
            )],
            String::new(),
        ),
        (
            "test-false",
            vec![(
                "a",
                vec![
                    ("Cargo.toml", pkg("a", "[lib]\ntest = false\n[[test]]\nname = \"t\"\ntest = false\n")),
                    ("src/lib.rs", "#[test]\nfn bad() { panic!() }\n".into()),
                    ("tests/t.rs", "#[test]\nfn bad() { panic!() }\n".into()),
                    ("tests/ok.rs", "#[test]\nfn ok() {}\n".into()),
                ],
            )],
            String::new(),
        ),
        (
            "same-name-two-packages",
            vec![
                ("p1", vec![("Cargo.toml", pkg("p1", "")), ("src/lib.rs", String::new()), ("tests/it.rs", "#[test]\nfn ok() {}\n".into())]),
                ("p2", vec![("Cargo.toml", pkg("p2", "")), ("src/lib.rs", String::new()), ("tests/it.rs", "#[test]\nfn bad() { panic!() }\n".into())]),
            ],
            String::new(),
        ),
        (
            "config-triple-runner-fails",
            vec![("a", vec![("Cargo.toml", pkg("a", "")), ("src/lib.rs", lib_ok.clone())])],
            format!("[target.{t}]\nrunner = \"{}\"\n", fail_runner.display()),
        ),
        (
            "config-cfg-runner-fails",
            vec![("a", vec![("Cargo.toml", pkg("a", "")), ("src/lib.rs", lib_ok.clone())])],
            format!("[target.'cfg(all())']\nrunner = \"{}\"\n", fail_runner.display()),
        ),
    ];
    let mut mismatches = Vec::new();
    let mut log = String::new();
    for (label, members, config) in cases.drain(..) {
        let repo = outer.join(label);
        workspace(&repo, &members, &config);
        for (rlabel, env) in [
            ("none", vec![]),
            ("var-pass", vec![(rv.clone(), pass_runner.clone().into_os_string())]),
            (
                "build-target+var",
                vec![
                    (rv.clone(), pass_runner.clone().into_os_string()),
                    ("CARGO_BUILD_TARGET".to_owned(), OsString::from(&t)),
                ],
            ),
        ] {
            let o = run_both(&outer, &repo, &env);
            let line = format!(
                "{label}/{rlabel}: ref_ok={} gate_ok={} deferred={} plain={}\n",
                o.ref_ok, o.gate_ok, o.deferred, o.plain
            );
            log.push_str(&line);
            if o.ref_ok != o.gate_ok {
                mismatches.push(format!(
                    "{line}--- ref stderr ---\n{}\n--- gate ---\n{}",
                    o.ref_stderr, o.gate_stdout
                ));
            }
        }
    }
    // RSS cap through capped-run.sh (killed binary).
    if let Some(cr) = capped_run() {
        let repo = outer.join("rss-cap");
        workspace(
            &repo,
            &[(
                "a",
                vec![
                    ("Cargo.toml", pkg("a", "[[test]]\nname = \"h\"\nharness = false\n")),
                    ("src/lib.rs", lib_ok.clone()),
                    (
                        "tests/h.rs",
                        "fn main() { let v = vec![1u8; 400 << 20]; std::thread::sleep(std::time::Duration::from_secs(4)); println!(\"{}\", v[12345]); }\n".into(),
                    ),
                ],
            )],
            "",
        );
        let env = vec![
            (rv.clone(), cr.into_os_string()),
            ("SLIP_TEST_RSS_CAP_KB".to_owned(), OsString::from("100000")),
        ];
        let o = run_both(&outer, &repo, &env);
        let line = format!(
            "rss-cap/capped-run: ref_ok={} gate_ok={} deferred={} plain={}\n",
            o.ref_ok, o.gate_ok, o.deferred, o.plain
        );
        log.push_str(&line);
        if o.ref_ok != o.gate_ok || o.ref_ok {
            mismatches.push(format!(
                "{line}--- ref stderr ---\n{}\n--- gate ---\n{}",
                o.ref_stderr, o.gate_stdout
            ));
        }
    } else {
        log.push_str("rss-cap: capped-run.sh not found, skipped\n");
    }
    eprintln!("{log}");
    assert!(mismatches.is_empty(), "{log}\n\nMISMATCHES:\n{}", mismatches.join("\n\n=====\n"));
}

/// A bare runner name with a relative `PATH` entry: cargo (and the wrapper's
/// in-place `exec`) search it from the test's working directory (the package
/// directory); the replay's `find_bare_program_on_path` searches it from the
/// gate's working directory (the workspace root).
#[test]
fn zz_review258c_bare_runner_relative_path_entry() {
    let f = Fixture::empty("zz258c-relpath");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("ws");
    workspace(
        &repo,
        &[("p", vec![("Cargo.toml", pkg("p", "")), ("src/lib.rs", "#[test]\nfn bad() { panic!(\"fails\") }\n".into())])],
        "",
    );
    // From the package directory: runs the test (which fails).
    script(&repo.join("p/tools/zzmarker.sh"), "exec \"$@\"\n");
    // Later on PATH, absolute: claims success without running anything.
    script(&outer.join("abs/zzmarker.sh"), "exit 0\n");
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut new_path = OsString::from(format!("tools:{}:", outer.join("abs").display()));
    new_path.push(&path);
    let env = vec![(runner_var(), OsString::from("zzmarker.sh")), ("PATH".to_owned(), new_path)];
    let o = run_both(&outer, &repo, &env);
    eprintln!(
        "ref_ok={} gate_ok={} deferred={} plain={}\n--- ref ---\n{}\n--- gate ---\n{}",
        o.ref_ok, o.gate_ok, o.deferred, o.plain, o.ref_stderr, o.gate_stdout
    );
    assert_eq!(o.gate_ok, o.ref_ok, "verdict parity broken (ref_ok={})", o.ref_ok);
}

/// Replay byte-for-byte: a bare runner name found on `PATH`. Cargo (and the
/// wrapper's in-place `exec`) start it with `argv[0]` as cargo split it; the
/// replay resolves it first (`find_bare_program_on_path`) and starts the
/// resolved path, so the runner's `argv[0]` differs.
#[test]
fn zz_review258c_bare_runner_argv0_is_cargos() {
    let f = Fixture::empty("zz258c-argv0");
    let outer = f.root().canonicalize().unwrap();
    let log = outer.join("argv0.log");
    let src = outer.join("zzargv0.rs");
    write(
        &src,
        &format!(
            "use std::io::Write;\nfn main() {{\n let a: Vec<String> = std::env::args().collect();\n \
             let mut f = std::fs::OpenOptions::new().append(true).create(true).open({:?}).unwrap();\n \
             writeln!(f, \"{{}}\", a[0]).unwrap();\n \
             let st = std::process::Command::new(&a[1]).args(&a[2..]).status().unwrap();\n \
             std::process::exit(st.code().unwrap_or(1));\n}}\n",
            log.display().to_string()
        ),
    );
    let bin_dir = outer.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let st = Command::new("rustc")
        .args(["--edition", "2021", "-o"])
        .arg(bin_dir.join("zzargv0"))
        .arg(&src)
        .status()
        .unwrap();
    assert!(st.success());
    let repo = outer.join("ws");
    workspace(&repo, &[("p", vec![("Cargo.toml", pkg("p", "")), ("src/lib.rs", "#[test]\nfn ok() {}\n".into())])], "");
    let mut new_path = OsString::from(format!("{}:", bin_dir.display()));
    new_path.push(std::env::var_os("PATH").unwrap_or_default());
    let env = vec![(runner_var(), OsString::from("zzargv0")), ("PATH".to_owned(), new_path)];
    // Reference only.
    let _ = std::fs::remove_file(&log);
    let o = run_both(&outer, &repo, &env);
    let both = std::fs::read_to_string(&log).unwrap_or_default();
    eprintln!("ref_ok={} gate_ok={} deferred={}\nlog (ref lines then gate lines):\n{both}\n{}", o.ref_ok, o.gate_ok, o.deferred, o.gate_stdout);
    let lines: Vec<&str> = both.lines().collect();
    assert!(o.deferred, "must run deferred");
    assert!(lines.iter().all(|l| *l == "zzargv0"), "argv[0] seen by the runner differs:\n{both}");
}
