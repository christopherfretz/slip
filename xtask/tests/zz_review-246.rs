//! Review 246 probes (not for landing as is). Each probe asserts the
//! contract the reviewer asks for, so each FAILS at ff958fed0: that failure
//! is the reproduction.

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
fn gate_test_step_sees(tag: &str, names: &[&str], caller: &[(&str, &str)]) -> (i32, String) {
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
             if [ \"$1\" = test ] && [ \"$2\" = --no-run ]; then cat '{}'; exit 0; fi\n\
             exit 0\n",
            f.path("meta.json").display(),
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
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("ci: ok"), "{stdout}");
    (code, std::fs::read_to_string(&seen).unwrap_or_default())
}

/// F1: `SLIP_P1_LIST=1` turns `slip_refactor`'s verify P1 (verify rejects
/// an image the planner converged on) into a pass
/// (`tests/common/verify_cli.rs:1027`, `verify_cli_part2.rs:351`;
/// "never set in the gate"), and the gate passes it to the test binaries.
/// Also the narrowing filters `SLIP_CASE` (`slip_refactor/tests/rename.rs:84`,
/// silent) and `SLIP_PITFALLS_ONLY` (`slip_cli/tests/pitfalls.rs:1536`).
#[test]
fn zz_review_246_f1_verdict_and_narrowing_vars_never_reach_test_binaries() {
    let names = ["SLIP_P1_LIST", "SLIP_CASE", "SLIP_PITFALLS_ONLY"];
    let caller =
        [("SLIP_P1_LIST", "1"), ("SLIP_CASE", "one-case"), ("SLIP_PITFALLS_ONLY", "one-row")];
    let (_, seen) = gate_test_step_sees("rv246-f1", &names, &caller);
    assert_eq!(seen, "", "a green gate's test binaries saw:\n{seen}");
}

/// F2: Kiln's `KILN_RESOURCE_DIR` (`kiln_driver/src/toolchain.rs:438`, read
/// from the process environment by every Slip parse through
/// `Args::parse_as`) and clang's own `CCC_OVERRIDE_OPTIONS`, `CPATH`,
/// `CPLUS_INCLUDE_PATH` reach the gate's test binaries (and so Slip's
/// parses and the clang oracle), and the `host:` line names none of them.
#[test]
fn zz_review_246_f2_oracle_env_never_reaches_test_binaries() {
    let names = ["KILN_RESOURCE_DIR", "CCC_OVERRIDE_OPTIONS", "CPATH", "CPLUS_INCLUDE_PATH"];
    let caller = [
        ("KILN_RESOURCE_DIR", "/opt/other-kiln/resource"),
        ("CCC_OVERRIDE_OPTIONS", "x-Werror"),
        ("CPATH", "/opt/other-include"),
        ("CPLUS_INCLUDE_PATH", "/opt/other-include"),
    ];
    let (_, seen) = gate_test_step_sees("rv246-f2", &names, &caller);
    assert_eq!(seen, "", "a green gate's test binaries saw:\n{seen}");
}

/// MF (mutant R2 survives): the WP-246 tests export only non-empty values
/// to the test binaries; an empty `SLIP_BIN`/`SLIP_CLANGXX` must not reach
/// them either. This probe PASSES at ff958fed0 (it is the missing test).
#[test]
fn zz_review_246_mf_empty_overrides_never_reach_test_binaries() {
    let names = ["SLIP_CLANG", "SLIP_CLANGXX", "SLIP_BIN"];
    let caller = [("SLIP_CLANG", ""), ("SLIP_CLANGXX", ""), ("SLIP_BIN", "")];
    let (_, seen) = gate_test_step_sees("rv246-mf", &names, &caller);
    assert_eq!(seen, "", "a green gate's test binaries saw:\n{seen}");
}
