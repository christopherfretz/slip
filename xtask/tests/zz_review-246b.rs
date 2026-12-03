//! Review 246 re-check b probes (not for landing as is), on 91857a5fc.
//! Round-1 probes adapted to FR1's rulings, plus new ones. A probe that
//! FAILS at 91857a5fc is a reproduction; its doc says which.

#![cfg(unix)]

mod common;

use common::Fixture;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

fn script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    f.write(rel, &format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}"));
    let p = f.path(rel);
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&p);
    p
}

fn esc(p: &std::path::Path) -> String {
    p.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"")
}

/// Runs `cargo xtask ci --step test` over a fake workspace whose one test
/// binary writes every variable of `names` it sees to `seen.log`, with
/// `caller` exported. Returns (exit code, the lines the binary logged).
fn gate_test_step_run(tag: &str, names: &[&str], caller: &[(&str, &str)]) -> (i32, String, String, String) {
    let f = Fixture::empty(tag);
    let seen = f.path("seen.log");
    let target = f.path("target");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::create_dir_all(f.path("cargo_home")).unwrap();
    std::fs::create_dir_all(f.path("crates/fake_default")).unwrap();
    let mut body = String::new();
    for n in names {
        body.push_str(&format!(
            "[ -n \"${{{n}+x}}\" ] && echo \"{n}=${{{n}}}\" >> '{}'\n",
            seen.display()
        ));
    }
    body.push_str("exit 0\n");
    let exe = script(&f, "bins/probe", &body);
    let id = "path+file:///fake/crates/fake_default#0.0.0";
    let manifest = f.path("crates/fake_default/Cargo.toml");
    let src = f.path("crates/fake_default/tests/probe.rs");
    f.write(
        "meta.json",
        &format!(
            r#"{{"target_directory":"{}","workspace_default_members":["{id}"],"packages":[{{"id":"{id}","name":"fake_default","version":"0.0.0","manifest_path":"{}","authors":[],"targets":[{{"name":"probe","kind":["test"],"src_path":"{}","test":true}}]}}]}}"#,
            esc(&target),
            esc(&manifest),
            esc(&src)
        ),
    );
    f.write(
        "test.jsonl",
        &format!(
            "{}\n{}\n",
            format_args!(
                r#"{{"reason":"compiler-artifact","package_id":"{id}","manifest_path":"{}","target":{{"kind":["test"],"name":"probe","src_path":"{}"}},"profile":{{"test":true}},"executable":"{}"}}"#,
                esc(&manifest),
                esc(&src),
                esc(&exe)
            ),
            r#"{"reason":"build-finished","success":true}"#
        ),
    );
    let cargo = script(
        &f,
        "bin/cargo",
        &format!(
            "if [ \"$1\" = metadata ]; then cat '{}'; exit 0; fi\n\
             if [ \"$1\" = test ] && [ \"$2\" = --no-run ]; then {}cat '{}'; exit 0; fi\n\
             exit 0\n",
            f.path("meta.json").display(),
            names
                .iter()
                .map(|n| format!(
                    "[ -n \"${{{n}+x}}\" ] && echo \"{n}=${{{n}}}\" >> '{}'; ",
                    f.path("cargo_seen.log").display()
                ))
                .collect::<String>(),
            f.path("test.jsonl").display()
        ),
    );
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
    cmd.args(["ci", "--step", "test"])
        .env("CARGO", &cargo)
        .env("CARGO_HOME", f.path("cargo_home"))
        .env("CARGO_TARGET_DIR", &target)
        .env("SLIP_TEST_ROOT", f.root())
        .env_remove("SLIP_BLESS")
        .env_remove("SLIP_CI_JOBS")
        .env_remove("SLIP_CI_EST_RSS_KB")
        .env_remove("SLIP_TEST_RSS_CAP_KB")
        .env_remove("SLIP_CI_HOST_ROOT")
        .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
        .env_remove("MAKEFLAGS");
    for (k, _) in std::env::vars_os() {
        if k.to_str().is_some_and(|k| k.starts_with("CARGO_TARGET_") && k.ends_with("_RUNNER")) {
            cmd.env_remove(&k);
        }
    }
    for n in names {
        cmd.env_remove(n);
    }
    for (k, v) in caller {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    let code = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    (
        code,
        stdout,
        std::fs::read_to_string(&seen).unwrap_or_default(),
        std::fs::read_to_string(f.path("cargo_seen.log")).unwrap_or_default(),
    )
}

fn gate_test_step_sees(tag: &str, names: &[&str], caller: &[(&str, &str)]) -> (i32, String) {
    let (code, stdout, seen, cargo_seen) = gate_test_step_run(tag, names, caller);
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("ci: ok"), "{stdout}");
    (code, format!("{seen}{cargo_seen}"))
}


/// Round-1 F1, adapted to the FR1 ruling (refuse at entry): with each
/// forbidden variable set, the gate fails before any binary runs.
/// PASSES at 91857a5fc.
#[test]
fn zz_review_246b_r1_f1_forbidden_vars_refused_before_any_binary() {
    let names = ["SLIP_P1_LIST", "SLIP_CASE", "SLIP_PITFALLS_ONLY", "WP172_INSPECT_ITEM9", "SLIP_WP086_DUMP_LIMIT"];
    for n in names {
        for v in ["1", ""] {
            let (code, stdout, seen, _) = gate_test_step_run("rv246b-f1", &names, &[(n, v)]);
            assert_eq!(code, 1, "{n}={v:?}: {stdout}");
            assert!(stdout.contains(&format!("ci: FAILED ({n} is set)")), "{n}: {stdout}");
            assert!(!stdout.contains("host:"), "{n}: host line printed: {stdout}");
            assert_eq!(seen, "", "{n}: a binary ran");
        }
    }
}

/// Round-1 F2, adapted: `KILN_RESOURCE_DIR` and `CCC_OVERRIDE_OPTIONS`
/// (now removed) reach neither the test binaries nor cargo. PASSES.
#[test]
fn zz_review_246b_r1_f2_removed_oracle_env_never_reaches_binaries_or_cargo() {
    let names = ["KILN_RESOURCE_DIR", "CCC_OVERRIDE_OPTIONS"];
    let caller = [("KILN_RESOURCE_DIR", "/opt/other-kiln/resource"), ("CCC_OVERRIDE_OPTIONS", "x-Werror")];
    let (_, seen) = gate_test_step_sees("rv246b-f2", &names, &caller);
    assert_eq!(seen, "", "a green gate's binaries or cargo saw:\n{seen}");
}

/// Round-1 MF probe, unchanged. PASSES.
#[test]
fn zz_review_246b_r1_mf_empty_overrides_never_reach_test_binaries() {
    let names = ["SLIP_CLANG", "SLIP_CLANGXX", "SLIP_BIN", "KILN_RESOURCE_DIR", "CCC_OVERRIDE_OPTIONS"];
    let caller = [("SLIP_CLANG", ""), ("SLIP_CLANGXX", ""), ("SLIP_BIN", ""), ("KILN_RESOURCE_DIR", ""), ("CCC_OVERRIDE_OPTIONS", "")];
    let (_, seen) = gate_test_step_sees("rv246b-mf", &names, &caller);
    assert_eq!(seen, "", "a green gate's binaries or cargo saw:\n{seen}");
}

/// Round-1 follow-up: `CPATH`/`CPLUS_INCLUDE_PATH`/`C_INCLUDE_PATH` still
/// reach the binaries (ruling: record, not remove) and the host line names
/// them. PASSES.
#[test]
fn zz_review_246b_r1_followup_include_env_recorded() {
    let names = ["CPATH", "CPLUS_INCLUDE_PATH", "C_INCLUDE_PATH"];
    let caller = [("CPATH", "/opt/a"), ("CPLUS_INCLUDE_PATH", ""), ("C_INCLUDE_PATH", "/opt/c")];
    let (code, stdout, _, _) = gate_test_step_run("rv246b-inc", &names, &caller);
    assert_eq!(code, 0, "{stdout}");
    let host = stdout.lines().find(|l| l.starts_with("host: ")).unwrap();
    assert!(host.ends_with("; CPATH=/opt/a; CPLUS_INCLUDE_PATH=; C_INCLUDE_PATH=/opt/c"), "{host}");
}

/// NEW (N2): `KILN_DEFAULT_GCC` is a compile-time input of Kiln
/// (`kiln_driver/src/toolchain.rs:399`, `option_env!`): the GCC whose
/// installation (libstdc++ headers) every Slip parse uses when the command
/// names none. The gate passes it to the cargo that builds the test
/// binaries, and the `host:` line does not name it. FAILS at 91857a5fc.
#[test]
fn zz_review_246b_kiln_default_gcc_never_reaches_the_build_unrecorded() {
    let names = ["KILN_DEFAULT_GCC"];
    let (code, stdout, seen, cargo_seen) =
        gate_test_step_run("rv246b-gcc", &names, &[("KILN_DEFAULT_GCC", "/opt/other-gcc/bin/g++")]);
    assert_eq!(code, 0, "{stdout}");
    let host = stdout.lines().find(|l| l.starts_with("host: ")).unwrap();
    assert!(
        cargo_seen.is_empty() || host.contains("KILN_DEFAULT_GCC"),
        "the build saw `{}` and the host line does not name it: {host}\n(binaries saw: {seen})",
        cargo_seen.trim()
    );
}

/// NEW (N3): the seeds `SLIP_VERIFY_SEED` (`slip_verify/tests/groups.rs:445`,
/// `common/mod.rs:556`) and `SLIP_REDUCE_SEED` (`slip_reduce/tests/order.rs:577`)
/// replace the pinned sample the gate checks; they reach the binaries and
/// the host line does not name them. FAILS at 91857a5fc.
#[test]
fn zz_review_246b_seeds_never_reach_test_binaries_unrecorded() {
    let names = ["SLIP_VERIFY_SEED", "SLIP_REDUCE_SEED"];
    let (code, stdout, seen, _) = gate_test_step_run(
        "rv246b-seed",
        &names,
        &[("SLIP_VERIFY_SEED", "7"), ("SLIP_REDUCE_SEED", "7")],
    );
    assert_eq!(code, 0, "{stdout}");
    let host = stdout.lines().find(|l| l.starts_with("host: ")).unwrap();
    assert!(seen.is_empty() || host.contains("SEED"), "binaries saw:\n{seen}host: {host}");
}
