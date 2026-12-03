//! Review probes for WP-257 (independent review, 2026-12-03). Each test
//! states the behaviour the gate SHOULD have; a failing test is a finding.

#![cfg(unix)]

mod common;

use common::Fixture;
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use xtask::ci::{self, Options};
use xtask::test_runner;

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("workspace root")
}

fn write_script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    let full = format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}");
    f.write(rel, &full);
    let path = f.path(rel);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&path);
    path
}

fn real_host_step_env() -> ci::StepEnv {
    let mut env = ci::StepEnv::from_process();
    env.bless = None;
    env.require_no_skips.clear();
    env
}

fn gate_lookup(env: &ci::StepEnv, name: &str) -> Option<OsString> {
    env.gate_env.iter().rev().find(|(k, _)| k == OsStr::new(name)).map(|(_, v)| v.clone())
}

fn find_on(path: &OsStr, name: &str) -> PathBuf {
    std::env::split_paths(path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("{name} not on PATH"))
}

fn prepend_path(env: &mut ci::StepEnv, dir: &Path) {
    let sys = gate_lookup(env, "PATH").unwrap_or_default();
    let joined =
        std::env::join_paths(std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&sys)))
            .unwrap();
    env.set_gate_var("PATH", joined);
}

fn run_preflight(env: &ci::StepEnv) -> (bool, String) {
    let cargo = env.cargo();
    let opts = Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(
        &opts,
        repo_root(),
        &cargo,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        env,
        &mut out,
    );
    (ok, String::from_utf8(out).unwrap())
}

/// R1 (V): the `transform`/`clang-lint` oracle runs `clang++-19` with the
/// test's own flags (no `-stdlib=`), so it uses clang's DEFAULT C++ library;
/// Kiln's default is libstdc++. Preflight only ever asks the oracle with an
/// explicit `-stdlib=libc++` (and `-nostdinc++`), so a `clang++-19` whose
/// default is libc++ (a `CLANG_DEFAULT_CXX_STDLIB=libc++` build, a clang
/// config file, a wrapper) passes preflight while Slip and the oracle parse
/// every `#include <vector>` against different libraries.
#[test]
fn review257_oracle_default_stdlib_differs_from_kiln_fails_preflight() {
    let f = Fixture::empty("r257-default-stdlib");
    let mut env = real_host_step_env();
    let real = find_on(&gate_lookup(&env, "PATH").unwrap(), "clang++-19");
    write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -stdlib=libc++ \"$@\"\n", real.display()),
    );
    prepend_path(&mut env, &f.path("bin"));
    let (ok, text) = run_preflight(&env);
    assert!(
        !ok,
        "oracle clang++-19 defaults to libc++ while Kiln defaults to libstdc++: \
         preflight must fail naming both libraries:\n{text}"
    );
}

/// R2 (V): Kiln selected a GCC installation (its libstdc++) while the
/// `clang++-19` oracle reports none (`Selected GCC installation:` absent):
/// the oracle parses without libstdc++, Slip with it. Preflight skips the
/// GCC comparison when the oracle reports nothing, and passes.
#[test]
fn review257_oracle_without_gcc_while_kiln_has_one_fails_preflight() {
    let f = Fixture::empty("r257-no-gcc");
    std::fs::create_dir_all(f.path("nogcc")).unwrap();
    let mut env = real_host_step_env();
    let real = find_on(&gate_lookup(&env, "PATH").unwrap(), "clang++-19");
    write_script(
        &f,
        "bin/clang++-19",
        &format!(
            "exec '{}' --gcc-toolchain='{}' \"$@\"\n",
            real.display(),
            f.path("nogcc").display()
        ),
    );
    prepend_path(&mut env, &f.path("bin"));
    let (ok, text) = run_preflight(&env);
    assert!(
        !ok,
        "Kiln has a GCC installation, the clang++-19 oracle has none: preflight must fail \
         naming both:\n{text}"
    );
}

/// R3 (MF): `slip toolchain --json` runs through `cargo run`, so through the
/// gate's `CARGO_TARGET_<triple>_RUNNER`; the `transform` step spawns the
/// built `slip` directly (no runner). A runner that changes the environment
/// makes the `host:` line name an LLVM the transform's `slip` does not use.
/// The `ci-env` probe already bypasses the runner for this reason.
#[test]
fn review257_host_line_names_what_the_directly_spawned_slip_selects() {
    let f = Fixture::empty("r257-runner");
    let mut env = real_host_step_env();
    let path = gate_lookup(&env, "PATH").unwrap();
    let real_clang = std::fs::canonicalize(find_on(&path, "clang++-19")).unwrap();
    // `/usr/lib/llvm-19/bin/clang` -> `/usr/lib/llvm-19`.
    let real_llvm = real_clang.parent().and_then(Path::parent).unwrap().to_path_buf();

    // A fake LLVM 22 first on PATH (the shape of `zz_review-246c-libcxx.sh`).
    let prefix = f.path("llvm-22");
    std::fs::create_dir_all(prefix.join("lib/clang/22")).unwrap();
    std::fs::create_dir_all(prefix.join("include/c++/v1")).unwrap();
    std::fs::write(prefix.join("include/c++/v1/ranges"), "// fake\n").unwrap();
    let prefix = prefix.canonicalize().unwrap();
    for tool in ["opt", "llc", "clang++"] {
        write_script(&f, &format!("llvm-22/bin/{tool}"), "exit 0\n");
    }
    write_script(
        &f,
        "llvm-22/bin/llvm-config",
        &format!(
            "case \"$1\" in --version) echo 22.1.0;; --prefix) echo '{}';; *) exit 0;; esac\n",
            prefix.display()
        ),
    );
    prepend_path(&mut env, &prefix.join("bin"));

    // A runner that pins Kiln to the real LLVM 19 for whatever runs under it.
    let runner = write_script(
        &f,
        "runner.sh",
        &format!("KILN_LLVM_DIR='{}'; export KILN_LLVM_DIR; exec \"$@\"\n", real_llvm.display()),
    );
    let triple = test_runner::target_triple_with_env(&env.gate_env).expect("triple");
    env.set_gate_var(test_runner::runner_env_var(&triple), runner.as_os_str());

    let (_ok, text) = run_preflight(&env);
    let first = text.lines().next().unwrap_or("");
    let parsed: BTreeMap<String, String> =
        ci::parse_host_line(first).expect("host line").into_iter().collect();

    // What the transform step's `slip` (spawned directly in the gate env)
    // selects.
    let target_dir = env
        .cargo_target_dir
        .clone()
        .unwrap_or_else(|| repo_root().join("target"));
    let slip = target_dir.join("debug").join("slip");
    let direct = test_runner::command_with_env(&slip, &env.gate_env)
        .args(["toolchain", "--json"])
        .current_dir(repo_root())
        .output()
        .expect("run slip directly");
    assert!(direct.status.success(), "{direct:?}");
    let tc = ci::parse_kiln_toolchain_json(&direct.stdout).expect("json");
    assert_eq!(tc.llvm_dir.as_deref(), Some(prefix.as_path()), "direct slip sees the fake 22");
    assert_eq!(
        parsed.get("kiln.llvm_dir").map(PathBuf::from).as_deref(),
        tc.llvm_dir.as_deref(),
        "host: line must name the LLVM the slip under test selects:\n{text}"
    );
}

/// R4 (confirmation): a versioned `llvm-config-22` (the Debian/apt.llvm.org
/// name) first on PATH fails preflight naming both LLVM selections.
#[test]
fn review257_versioned_llvm_config_22_fails_preflight() {
    let f = Fixture::empty("r257-llvm-config-22");
    let mut env = real_host_step_env();
    let prefix = f.path("llvm-22");
    std::fs::create_dir_all(prefix.join("lib/clang/22")).unwrap();
    std::fs::create_dir_all(prefix.join("include/c++/v1")).unwrap();
    std::fs::write(prefix.join("include/c++/v1/ranges"), "// fake\n").unwrap();
    let prefix = prefix.canonicalize().unwrap();
    for tool in ["opt", "llc", "clang++"] {
        write_script(&f, &format!("llvm-22/bin/{tool}"), "exit 0\n");
    }
    write_script(
        &f,
        "llvm-22/bin/llvm-config-22",
        &format!(
            "case \"$1\" in --version) echo 22.1.0;; --prefix) echo '{}';; *) exit 0;; esac\n",
            prefix.display()
        ),
    );
    // Only the versioned name is on PATH (a separate directory).
    let shim = f.path("shim");
    std::fs::create_dir_all(&shim).unwrap();
    std::os::unix::fs::symlink(prefix.join("bin/llvm-config-22"), shim.join("llvm-config-22"))
        .unwrap();
    prepend_path(&mut env, &shim);
    let (ok, text) = run_preflight(&env);
    assert!(!ok, "{text}");
    assert!(text.contains("LLVM 22") && text.contains("LLVM 19"), "{text}");
    assert!(text.contains(&prefix.display().to_string()), "{text}");
}

/// R5 (mutant M6 gap): `slip toolchain --json` that prints a valid answer
/// and then exits non-zero (a panic after printing, a crash at exit) must
/// fail preflight. No WP-257 test pins the exit status separately from the
/// JSON: with the status check removed, every existing test still passes.
#[test]
fn review257_valid_json_with_nonzero_exit_fails_preflight() {
    let f = Fixture::empty("r257-json-exit");
    let env = real_host_step_env();
    let cargo = env.cargo();
    let real = test_runner::command_with_env(&cargo, &env.gate_env)
        .args(["run", "--quiet", "--package", "slip_cli", "--bin", "slip", "--", "toolchain", "--json"])
        .current_dir(repo_root())
        .output()
        .expect("slip toolchain --json");
    assert!(real.status.success(), "{real:?}");
    std::fs::write(f.path("tc.json"), &real.stdout).unwrap();
    let fake = f.path("cargo");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_fake-cargo"), &fake).unwrap();
    std::fs::write(
        f.path("cargo.cfg"),
        format!("slip_toolchain_json={}\nslip_toolchain_exit=3\n", f.path("tc.json").display()),
    )
    .unwrap();
    let info = ci::probe_host_with_cargo(repo_root(), fake.as_os_str(), &env);
    let failures = ci::check_preflight(&info, &env);
    assert!(
        failures.iter().any(|m| m.contains("failed to query Kiln toolchain")),
        "a non-zero exit must fail preflight even with valid JSON: {failures:?} / {info:?}"
    );
}
