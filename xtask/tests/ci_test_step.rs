//! Real-cargo and structural tests for `cargo xtask ci`'s `test` and `kiln`
//! steps (`docs/design/notes/258r-test-step-from-cargo.md`, WP-258 FR2/FR3).
//!
//! Kept in its own integration test binary so `cargo xtask ci --step test`
//! runs it concurrently with `xtask/tests/ci.rs` and `xtask/tests/ci_differential.rs`.

#[path = "common/ci_support.rs"]
mod ci_support;
mod common;

use ci_support::{host_target_triple, write_cargo_script};
use common::{
    Fixture, PathAdj, make_script, wp258_real_workspace, wp258_run_ref_and_gate,
    wp258_run_ref_and_gate_path, write_xtask_stub,
};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use xtask::{ci, test_runner};

fn real_cargo_ci(
    repo: &Path,
    cargo_home: &Path,
    target_dir: &Path,
    scratch: &Path,
    steps: &[&str],
) -> std::process::Output {
    let real_cargo = ci::cargo();
    let mut base = common::gate_fixture_env();
    common::set_fixture_env(&mut base, "CARGO", &real_cargo);
    common::set_fixture_env(&mut base, "CARGO_HOME", cargo_home);
    common::set_fixture_env(&mut base, "CARGO_TARGET_DIR", target_dir);
    // test-scratch: one case owner: the environment map supplies this fixture's private root.
    common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", scratch);
    common::remove_fixture_env(&mut base, "CARGO_BUILD_TARGET");
    let mut cmd = Command::new(&real_cargo);
    // These workspaces exercise the Cargo contract without a Clang oracle.
    cmd.args(["xtask", "ci", "--quick"]);
    for step in steps {
        cmd.args(["--step", step]);
    }
    cmd.current_dir(repo).env_clear().envs(base);
    cmd.output().unwrap()
}

fn plain_cargo_test(repo: &Path, cargo_home: &Path, target_dir: &Path) -> std::process::Output {
    let mut base = common::gate_fixture_env();
    common::set_fixture_env(&mut base, "CARGO_HOME", cargo_home);
    common::set_fixture_env(&mut base, "CARGO_TARGET_DIR", target_dir);
    common::remove_fixture_env(&mut base, "CARGO_BUILD_TARGET");
    common::set_gate_build_settings(&mut base);
    Command::new(ci::cargo()).arg("test").current_dir(repo).env_clear().envs(base).output().unwrap()
}

fn write_build_dep_workspace(
    repo: &Path,
    xtask_member: &str,
    default_members: &str,
    extra_on_build_dep: bool,
) {
    let repo_write = |rel: &str, text: &str| {
        let p = repo.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
    };
    repo_write(
        "Cargo.toml",
        &format!(
            "[workspace]\nmembers = [\"{xtask_member}\", \"tiny\", \"p\", \"q\"]\n\
             default-members = [{default_members}]\nresolver = \"2\"\n"
        ),
    );
    repo_write(".cargo/config.toml", "[alias]\nxtask = \"run --quiet --package xtask --\"\n");
    repo_write(
        "tiny/Cargo.toml",
        "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    repo_write("tiny/src/lib.rs", "#[test]\nfn tiny_ok() { assert_eq!(1 + 1, 2); }\n");
    repo_write(
        "p/Cargo.toml",
        "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
         build = \"build.rs\"\n[features]\nextra = []\n",
    );
    repo_write(
        "p/build.rs",
        "fn main() {\n    println!(\"cargo:rustc-env=PFEAT={}\", \
         std::env::var(\"CARGO_FEATURE_EXTRA\").is_ok());\n}\n",
    );
    repo_write(
        "p/src/lib.rs",
        "pub fn f() -> &'static str { env!(\"PFEAT\") }\n\
         #[test]\nfn own_run() {\n    \
         assert_eq!(std::env::var(\"OUT_DIR\").unwrap(), env!(\"OUT_DIR\"));\n    \
         assert_eq!(std::env::var(\"PFEAT\").unwrap(), env!(\"PFEAT\"));\n}\n",
    );
    let features = if extra_on_build_dep { ", features = [\"extra\"]" } else { "" };
    repo_write(
        "q/Cargo.toml",
        &format!(
            "[package]\nname = \"q\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
             build = \"build.rs\"\n[dependencies]\np = {{ path = \"../p\" }}\n\
             [build-dependencies]\np = {{ path = \"../p\"{features} }}\n"
        ),
    );
    repo_write("q/build.rs", "fn main() {\n    let _ = p::f();\n}\n");
    repo_write(
        "q/src/lib.rs",
        "pub fn g() -> &'static str { p::f() }\n#[test]\nfn t() { assert!(!g().is_empty()); }\n",
    );
}

/// WP-258 (Design 258r): postponing each test binary's invocation directly from
/// Cargo gives every test its own `OUT_DIR` and build-script env even when
/// Cargo runs a package's build script twice (R7, S2-config, S2-env, untested-dep).
#[test]
fn wp258_two_build_script_runs_receive_cargos_exact_env() {
    let f = Fixture::empty("wp258-two-build-runs");
    let outer = f.root().canonicalize().unwrap();
    let target_dir = outer.join("target");
    let repo = outer.join("repo");
    std::fs::create_dir_all(&target_dir).unwrap();
    write_xtask_stub(&repo.join("xtask"));
    let triple = host_target_triple();
    for (case, default_members, extra, build_target_cfg, build_target_env) in [
        ("R7", "\"tiny\", \"p\", \"q\"", true, false, false),
        ("S2-config", "\"tiny\", \"p\", \"q\"", false, true, false),
        ("S2-env", "\"tiny\", \"p\", \"q\"", false, true, true),
        ("untested-dep", "\"tiny\", \"q\"", true, false, false),
    ] {
        let dir = outer.join(case);
        let cargo_home = dir.join("cargo_home");
        std::fs::create_dir_all(&cargo_home).unwrap();
        std::fs::write(cargo_home.join("config.toml"), "").unwrap();
        write_build_dep_workspace(&repo, "xtask", default_members, extra);
        if build_target_cfg {
            let cfg = repo.join(".cargo/config.toml");
            let text = format!(
                "{}\n[build]\ntarget = \"{triple}\"\n",
                std::fs::read_to_string(&cfg).unwrap()
            );
            std::fs::write(&cfg, text).unwrap();
        }
        let mut base = common::gate_fixture_env();
        common::set_fixture_env(&mut base, "CARGO_MANIFEST_DIR", repo.join("xtask"));
        common::set_fixture_env(&mut base, "CARGO", ci::cargo());
        common::set_fixture_env(&mut base, "CARGO_HOME", &cargo_home);
        common::set_fixture_env(&mut base, "CARGO_TARGET_DIR", &target_dir);
        // test-scratch: one case owner: the environment map supplies this fixture's private root.
        common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &dir);
        if build_target_env {
            common::set_fixture_env(&mut base, "CARGO_BUILD_TARGET", &triple);
        }
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
        cmd.args(["ci", "--quick", "--step", "test"]).current_dir(&repo).env_clear().envs(base);
        let out = cmd.output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{case}:\nstdout:\n{stdout}\nstderr:\n{stderr}");
        assert!(stdout.contains("ci: ok\n"), "{case}: {stdout}");
    }
}

/// WP-258 (Design 258r contract item 6; flipped from
/// `wp258_test_runner_refuses_cargo_config_runners`): real cargo, every
/// `CARGO_TARGET_*_RUNNER` removed for R1–R4 + neon, plus env-beats-config.
#[test]
#[allow(clippy::too_many_lines, reason = "real-cargo R1–R4 and env-beats-config matrix")]
fn wp258_config_runners_are_cargos() {
    let f = Fixture::empty("wp258-config-runners");
    let outer = f.root().canonicalize().unwrap();
    let target_dir = outer.join("target");
    let empty_home = outer.join("empty_home");
    let repo = outer.join("repo");
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&empty_home).unwrap();
    wp258_real_workspace(
        &repo,
        &[(
            "tiny",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("src/lib.rs", "#[test]\nfn tiny_ok() { assert_eq!(1 + 1, 2); }\n"),
            ],
        )],
        "",
    );
    let alias_hdr = "[alias]\nxtask = \"run --quiet --package xtask --\"\n";
    let triple = host_target_triple();
    let runner_var = test_runner::runner_env_var(&triple);
    let real_cargo = ci::cargo();

    let runner = |path: &Path, tag: &str, log: &Path| {
        make_script(path, &format!("echo \"{tag} $*\" >> '{}'\nexec \"$@\"\n", log.display()));
    };
    let tiny_tags = |log: &Path| -> Vec<String> {
        std::fs::read_to_string(log)
            .unwrap_or_default()
            .lines()
            .filter(|l| l.contains("/deps/tiny-"))
            .map(|l| l.split(' ').next().unwrap_or_default().to_owned())
            .collect()
    };

    for case in ["R1", "R2", "R3", "R4", "R4-neon"] {
        let dir = outer.join(case);
        let cargo_home = dir.join("cargo_home");
        let log = dir.join("runner.log");
        std::fs::create_dir_all(&cargo_home).unwrap();
        let _ = std::fs::remove_file(outer.join(".cargo/config.toml"));
        std::fs::write(repo.join(".cargo/config.toml"), alias_hdr).unwrap();
        match case {
            "R1" => {
                let (a, b) = (dir.join("runA"), dir.join("runB"));
                runner(&a, "A", &log);
                runner(&b, "B", &log);
                std::fs::write(
                    cargo_home.join("config.toml"),
                    format!("[target.{triple}]\nrunner = \"{}\"\n", a.display()),
                )
                .unwrap();
                std::fs::write(
                    repo.join(".cargo/config.toml"),
                    format!("{alias_hdr}[target.'cfg(all())']\nrunner = \"{}\"\n", b.display()),
                )
                .unwrap();
            }
            "R2" => {
                let w = dir.join("runW");
                runner(&w, "W", &log);
                std::fs::write(
                    cargo_home.join("config.toml"),
                    format!(
                        "[target.'cfg(target_pointer_width = \"64\")']\nrunner = \"{}\"\n",
                        w.display()
                    ),
                )
                .unwrap();
            }
            "R4" => {
                let d = dir.join("runD");
                runner(&d, "D", &log);
                std::fs::write(
                    cargo_home.join("config.toml"),
                    format!("[target.'cfg(debug_assertions)']\nrunner = \"{}\"\n", d.display()),
                )
                .unwrap();
            }
            "R4-neon" => {
                let n = dir.join("runN");
                runner(&n, "N", &log);
                std::fs::write(
                    cargo_home.join("config.toml"),
                    format!(
                        "[target.'cfg(target_feature = \"neon\")']\nrunner = \"{}\"\n",
                        n.display()
                    ),
                )
                .unwrap();
            }
            _ => {
                std::fs::write(cargo_home.join("config.toml"), "").unwrap();
                runner(&outer.join("rel/runA"), "A-parent", &log);
                runner(&repo.join("rel/runA"), "A-repo", &log);
                std::fs::create_dir_all(outer.join(".cargo")).unwrap();
                std::fs::write(
                    outer.join(".cargo/config.toml"),
                    format!("[target.{triple}]\nrunner = \"rel/runA\"\n"),
                )
                .unwrap();
            }
        }

        let mut base = common::gate_fixture_env();
        common::set_fixture_env(&mut base, "CARGO", &real_cargo);
        common::set_fixture_env(&mut base, "CARGO_HOME", &cargo_home);
        common::set_fixture_env(&mut base, "HOME", &empty_home);
        common::set_fixture_env(&mut base, "CARGO_TARGET_DIR", &target_dir);
        // test-scratch: one case owner: the environment map supplies this fixture's private root.
        common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &dir);
        common::set_gate_build_settings(&mut base);

        let _ = std::fs::remove_file(&log);
        let mut ref_env = base.clone();
        common::set_fixture_env(&mut ref_env, ci::REQUIRE_ALL, "1");
        let ref_out = Command::new(&real_cargo)
            .args(["test", "--no-fail-fast", "--", "--show-output"])
            .current_dir(&repo)
            .env_clear()
            .envs(ref_env)
            .output()
            .unwrap();
        let ref_tags = tiny_tags(&log);

        let _ = std::fs::remove_file(&log);
        let mut gate_env = base.clone();
        common::set_fixture_env(&mut gate_env, "CARGO_MANIFEST_DIR", repo.join("xtask"));
        let gate_out = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(["ci", "--quick", "--step", "test"])
            .current_dir(&repo)
            .env_clear()
            .envs(gate_env)
            .output()
            .unwrap();
        let gate_stdout = String::from_utf8_lossy(&gate_out.stdout);
        let gate_stderr = String::from_utf8_lossy(&gate_out.stderr);
        let gate_tags = tiny_tags(&log);

        assert_eq!(
            gate_out.status.success(),
            ref_out.status.success(),
            "{case}: gate verdict must match reference cargo test:\ngate stdout:\n{gate_stdout}\ngate stderr:\n{gate_stderr}\nref stderr:\n{}",
            String::from_utf8_lossy(&ref_out.stderr)
        );
        assert!(ref_out.status.success(), "{case}: expected passing reference");
        assert!(gate_stdout.contains("ci: ok\n"), "{case}:\n{gate_stdout}");
        // Design 258r2 §4 and §11 item 1: a triple runner from a config
        // file beats the gate's override, so cargo runs every binary itself
        // in B (`R = ∅`), the attempt is void and the plain run runs each
        // once more; a `cfg` runner in a file makes cargo refuse B at once.
        if matches!(case, "R1" | "R3") {
            let twice: Vec<String> = ref_tags.iter().chain(&ref_tags).cloned().collect();
            assert_eq!(gate_tags, twice, "{case}: B and the plain run use cargo's exact runner");
            assert!(
                gate_stdout.contains(&format!(
                    "(no record of 1 of 1 test binaries{})",
                    ci::NO_RECORD_CAUSES
                )),
                "{case}: {gate_stdout}"
            );
        } else {
            assert_eq!(gate_tags, ref_tags, "{case}: gate must run cargo's exact runner");
        }
        if case != "R4-neon" {
            assert!(!gate_tags.is_empty(), "{case}: printing runner must have executed");
        }
    }

    // Env beats config: with R1 + R3 config runners present simultaneously,
    // exporting `CARGO_TARGET_<T>_RUNNER` gives `ci: ok`, runs deferred, names
    // the variable's runner in the header, and only the variable's runner wraps
    // test binaries.
    // (The short name `ebc` dates from the path sockets of round 4; the
    // session's socket is abstract since fix round 5.)
    let dir = outer.join("ebc");
    let cargo_home = dir.join("cargo_home");
    let log = dir.join("runner.log");
    std::fs::create_dir_all(&cargo_home).unwrap();
    let (a, b, env_r) = (dir.join("runA"), dir.join("runB"), dir.join("runEnv"));
    runner(&a, "A", &log);
    runner(&b, "B", &log);
    runner(&outer.join("rel/runA"), "REL", &log);
    runner(&env_r, "ENV", &log);
    std::fs::create_dir_all(outer.join(".cargo")).unwrap();
    std::fs::write(
        outer.join(".cargo/config.toml"),
        format!("[target.{triple}]\nrunner = \"rel/runA\"\n"),
    )
    .unwrap();
    std::fs::write(
        cargo_home.join("config.toml"),
        format!("[target.{triple}]\nrunner = \"{}\"\n", a.display()),
    )
    .unwrap();
    std::fs::write(
        repo.join(".cargo/config.toml"),
        format!("{alias_hdr}[target.'cfg(all())']\nrunner = \"{}\"\n", b.display()),
    )
    .unwrap();

    let mut base = common::gate_fixture_env();
    common::set_fixture_env(&mut base, "CARGO", &real_cargo);
    common::set_fixture_env(&mut base, "CARGO_HOME", &cargo_home);
    common::set_fixture_env(&mut base, "HOME", &empty_home);
    common::set_fixture_env(&mut base, "CARGO_TARGET_DIR", &target_dir);
    // test-scratch: one case owner: the environment map supplies this fixture's private root.
    common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &dir);
    common::set_fixture_env(&mut base, "CARGO_MANIFEST_DIR", repo.join("xtask"));
    common::set_fixture_env(&mut base, &runner_var, &env_r);
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["ci", "--quick", "--step", "test"])
        .current_dir(&repo)
        .env_clear()
        .envs(base)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "env runner must beat config runners:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("ci: ok\n"), "{stdout}");
    assert!(stdout.contains(&format!("runner={})", env_r.display())), "{stdout}");
    assert_eq!(tiny_tags(&log), ["ENV"], "only env runner may wrap test binaries");
}

/// WP-258 carried VPA: every `CARGO_PKG_*` matches Cargo's compile-time `env!`
/// and `xtask`'s own metadata never leaks into tested packages.
#[test]
#[allow(clippy::too_many_lines, reason = "real-cargo VPA repro plus xtask-leak negative check")]
fn wp258_vpa_cargo_pkg_metadata_and_no_xtask_leak() {
    let f = Fixture::empty("wp258-vpa");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    let empty_home = outer.join("empty_home");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::create_dir_all(&empty_home).unwrap();

    let repo_write = |rel: &str, text: &str| {
        let p = repo.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&p, text).unwrap();
    };
    repo_write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"xtask\", \"p\", \"q\"]\ndefault-members = [\"p\", \"q\"]\nresolver = \"2\"\n",
    );
    repo_write(".cargo/config.toml", "[alias]\nxtask = \"run --quiet --package xtask --\"\n");
    repo_write(
        "xtask/Cargo.toml",
        "[package]\nname = \"xtask\"\nversion = \"9.9.9\"\nedition = \"2024\"\n\
         rust-version = \"1.86\"\nreadme = \"XTASK_README.md\"\nlicense-file = \"XTASK_LICENSE\"\n",
    );
    repo_write("xtask/XTASK_README.md", "xr\n");
    repo_write("xtask/XTASK_LICENSE", "xl\n");
    let real_xtask = env!("CARGO_BIN_EXE_xtask").replace('\\', "\\\\").replace('"', "\\\"");
    repo_write(
        "xtask/src/main.rs",
        &format!(
            "fn main() {{\n\
                 let status = std::process::Command::new(\"{real_xtask}\")\n\
                     .args(std::env::args_os().skip(1))\n\
                     .status()\n\
                     .expect(\"spawn real xtask\");\n\
                 std::process::exit(status.code().unwrap_or(1));\n\
             }}\n"
        ),
    );
    repo_write(
        "p/Cargo.toml",
        "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
         rust-version = \"1.85\"\nreadme = \"README.md\"\nlicense-file = \"LICENSE\"\n",
    );
    repo_write("p/README.md", "r\n");
    repo_write("p/LICENSE", "l\n");
    repo_write(
        "p/src/lib.rs",
        "#[test]\nfn rv() {\n\
             assert_eq!(std::env::var(\"CARGO_PKG_RUST_VERSION\").ok().as_deref(), Some(env!(\"CARGO_PKG_RUST_VERSION\")));\n\
             assert_eq!(std::env::var(\"CARGO_PKG_RUST_VERSION\").unwrap(), \"1.85\");\n\
         }\n\
         #[test]\nfn readme() {\n\
             assert_eq!(std::env::var(\"CARGO_PKG_README\").ok().as_deref(), Some(env!(\"CARGO_PKG_README\")));\n\
             assert_eq!(std::env::var(\"CARGO_PKG_README\").unwrap(), \"README.md\");\n\
         }\n\
         #[test]\nfn lf() {\n\
             assert_eq!(std::env::var(\"CARGO_PKG_LICENSE_FILE\").ok().as_deref(), Some(env!(\"CARGO_PKG_LICENSE_FILE\")));\n\
             assert_eq!(std::env::var(\"CARGO_PKG_LICENSE_FILE\").unwrap(), \"LICENSE\");\n\
         }\n\
         #[test]\nfn no_inherited_extra() {\n\
             assert!(std::env::var_os(\"CARGO_MANIFEST_LINKS\").is_none());\n\
             assert!(std::env::var_os(\"SLIP_CI_TEST_PLAN\").is_none());\n\
         }\n",
    );
    repo_write(
        "q/Cargo.toml",
        "[package]\nname = \"q\"\nversion = \"0.2.0\"\nedition = \"2024\"\n",
    );
    repo_write(
        "q/src/lib.rs",
        "#[test]\nfn empty_fields_do_not_inherit_xtask() {\n\
             assert_eq!(std::env::var(\"CARGO_PKG_RUST_VERSION\").ok().as_deref(), Some(env!(\"CARGO_PKG_RUST_VERSION\")));\n\
             assert_eq!(std::env::var(\"CARGO_PKG_RUST_VERSION\").unwrap(), \"\");\n\
             assert_eq!(std::env::var(\"CARGO_PKG_README\").ok().as_deref(), Some(env!(\"CARGO_PKG_README\")));\n\
             assert_eq!(std::env::var(\"CARGO_PKG_README\").unwrap(), \"\");\n\
             assert_eq!(std::env::var(\"CARGO_PKG_LICENSE_FILE\").ok().as_deref(), Some(env!(\"CARGO_PKG_LICENSE_FILE\")));\n\
             assert_eq!(std::env::var(\"CARGO_PKG_LICENSE_FILE\").unwrap(), \"\");\n\
             assert!(std::env::var_os(\"CARGO_MANIFEST_LINKS\").is_none());\n\
             assert!(std::env::var_os(\"SLIP_CI_TEST_PLAN\").is_none());\n\
         }\n",
    );

    let real_cargo = ci::cargo();
    let mut base = common::gate_fixture_env();
    common::set_fixture_env(&mut base, "CARGO", &real_cargo);
    common::set_fixture_env(&mut base, "CARGO_HOME", &cargo_home);
    common::set_fixture_env(&mut base, "HOME", &empty_home);
    common::set_fixture_env(&mut base, "CARGO_TARGET_DIR", &target_dir);
    // test-scratch: one case owner: the environment map supplies this fixture's private root.
    common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &outer);
    let out = Command::new(&real_cargo)
        .args(["xtask", "ci", "--quick", "--step", "test"])
        .current_dir(&repo)
        .env_clear()
        .envs(base)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "VPA must pass with ci: ok:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("ci: ok\n"), "{stdout}");
}

/// WP-258 carried N2: native dylib in `OUT_DIR` (under target dir with `=`) and
/// proc-macro crate with lib `#[test]`s both pass with real Cargo (`ci: ok`).
#[test]
fn wp258_n2_library_search_path_native_dylib_and_proc_macro() {
    let f = Fixture::empty("wp258-n2-dylib");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("tgt=n2");
    let cargo_home = outer.join("cargo_home");
    let empty_home = outer.join("empty_home");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::create_dir_all(&empty_home).unwrap();
    std::fs::write(cargo_home.join("config.toml"), "").unwrap();

    let repo_write = |rel: &str, text: &str| {
        let p = repo.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&p, text).unwrap();
    };
    repo_write(".cargo/config.toml", "[alias]\nxtask = \"run --quiet --package xtask --\"\n");
    write_xtask_stub(&repo.join("xtask"));

    repo_write(
        "nativep/Cargo.toml",
        "[package]\nname = \"nativep\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    repo_write(
        "nativep/build.rs",
        "use std::process::Command;\n\
         fn main() {\n\
             let out = std::env::var(\"OUT_DIR\").unwrap();\n\
             let c = format!(\"{out}/pl.c\");\n\
             std::fs::write(&c, \"int pl_val(void) { return 42; }\\n\").unwrap();\n\
             let so = format!(\"{out}/libpl.so\");\n\
             assert!(Command::new(\"cc\").args([\"-shared\", \"-fPIC\", \"-o\", &so, &c]).status().unwrap().success());\n\
             println!(\"cargo:rustc-link-search=native={out}\");\n\
             println!(\"cargo:rustc-link-lib=dylib=pl\");\n\
         }\n",
    );
    repo_write(
        "nativep/src/lib.rs",
        "unsafe extern \"C\" { fn pl_val() -> i32; }\n\
         #[test]\nfn links_native_so_from_out_dir() {\n\
             assert_eq!(unsafe { pl_val() }, 42);\n\
         }\n",
    );
    repo_write(
        "pm/Cargo.toml",
        "[package]\nname = \"pm\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
         [lib]\nproc-macro = true\n",
    );
    repo_write(
        "pm/src/lib.rs",
        "extern crate proc_macro;\n\
         #[test]\nfn proc_macro_unit_test_finds_libstd() {\n\
             assert_eq!(2 + 2, 4);\n\
         }\n",
    );

    for (tag, members) in [("N2a-native-dylib", "\"nativep\""), ("N2b-proc-macro", "\"pm\"")] {
        repo_write(
            "Cargo.toml",
            &format!(
                "[workspace]\nmembers = [\"xtask\", \"nativep\", \"pm\"]\n\
                 default-members = [{members}]\nresolver = \"2\"\n"
            ),
        );
        let out = real_cargo_ci(&repo, &cargo_home, &target_dir, &outer, &["test"]);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{tag}: gate must pass with ci: ok:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert!(stdout.contains("ci: ok\n"), "{tag}:\n{stdout}");
    }
}

/// WP-258 Ruling A (Finding 2): `rustc-link-search` outside Cargo's target
/// directory is omitted from the dynamic library search path, so both `cargo
/// test` and the gate fail identically.
#[test]
fn wp258_n2_link_search_outside_target_dir_is_not_on_library_path() {
    let f = Fixture::empty("wp258-n2-outside-target");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    let libdir = outer.join("outside-lib");
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::create_dir_all(&libdir).unwrap();
    std::fs::write(libdir.join("pl.c"), "int pl_val(void) { return 42; }\n").unwrap();
    assert!(
        Command::new("cc")
            .args(["-shared", "-fPIC", "-o"])
            .arg(libdir.join("libpl.so"))
            .arg(libdir.join("pl.c"))
            .status()
            .unwrap()
            .success()
    );
    let build_rs = format!(
        "fn main() {{\n\
             println!(\"cargo:rustc-link-search=native={}\");\n\
             println!(\"cargo:rustc-link-lib=dylib=pl\");\n\
         }}\n",
        libdir.display()
    );
    wp258_real_workspace(
        &repo,
        &[(
            "p",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("build.rs", &build_rs),
                (
                    "src/lib.rs",
                    "unsafe extern \"C\" { fn pl_val() -> i32; }\n\
                     #[test]\nfn links() { assert_eq!(unsafe { pl_val() }, 42); }\n",
                ),
            ],
        )],
        "",
    );
    let ct = plain_cargo_test(&repo, &cargo_home, &target_dir);
    assert!(!ct.status.success(), "cargo test must fail (library outside target dir)");

    let out = real_cargo_ci(&repo, &cargo_home, &target_dir, &outer, &["test"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(!stdout.contains("ci: ok"), "cargo test fails; the gate must not pass:\n{stdout}");
    assert!(stdout.contains("ci: FAILED (test)"), "{stdout}");
}

/// WP-258 Ruling A (Finding 3, full env diff against Cargo + VPA precedence):
/// build script emitting `CARGO_PKG_NAME=overridden` does not override Cargo's
/// own `CARGO_PKG_NAME=p`; full env diff against `cargo test` has zero diffs.
#[test]
#[allow(clippy::too_many_lines, reason = "full Cargo vs gate env diff across lib and it targets")]
fn wp258_vpa_build_script_env_does_not_override_cargo_pkg() {
    let f = Fixture::empty("wp258-env-diff");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    std::fs::create_dir_all(&cargo_home).unwrap();
    let dump = outer.join("dump");
    let lib_rs = format!(
        "#[test]\nfn dump() {{\n\
             assert_eq!(std::env::var(\"CARGO_PKG_NAME\").unwrap(), \"p\");\n\
             assert_eq!(std::env::var(\"FROM_BUILD\").unwrap(), \"1\");\n\
             assert!(std::env::var_os(\"SLIP_CI_TEST_PLAN\").is_none());\n\
             let mut v: Vec<(String, String)> = std::env::vars()\n\
                 .filter(|(k, _)| k.starts_with(\"CARGO\") || k.contains(\"LIBRARY_PATH\") || k == \"OUT_DIR\" || k.starts_with(\"FROM_BUILD\"))\n\
                 .collect();\n\
             v.sort();\n\
             let s: String = v.iter().map(|(k, x)| format!(\"{{k}}={{x}}\\n\")).collect();\n\
             let s = format!(\"{{s}}_CWD={{}}\\n_CT_PKG_NAME={{}}\\n\", std::env::current_dir().unwrap().display(), env!(\"CARGO_PKG_NAME\"));\n\
             std::fs::write(format!(\"{}-{{}}.txt\", env!(\"CARGO_CRATE_NAME\")), s).unwrap();\n\
         }}\n",
        dump.display()
    );
    wp258_real_workspace(
        &repo,
        &[(
            "p",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"p\"\nversion = \"1.2.3-beta.1+b7\"\nedition = \"2024\"\n\
                     authors = [\"A <a@x>\", \"B\"]\ndescription = \"line1\\nline2\"\n\
                     homepage = \"https://h\"\nrepository = \"https://r\"\nlicense = \"MIT\"\n\
                     rust-version = \"1.85\"\nkeywords = [\"k\"]\nlinks = \"zzl\"\n",
                ),
                ("README.md", "auto-detected readme\n"),
                (
                    "build.rs",
                    "fn main() {\n\
                         println!(\"cargo:rustc-env=FROM_BUILD=1\");\n\
                         println!(\"cargo:rustc-env=CARGO_PKG_NAME=overridden\");\n\
                     }\n",
                ),
                ("src/lib.rs", &lib_rs),
                ("src/main.rs", "fn main() {}\n"),
                ("tests/it.rs", &lib_rs),
            ],
        )],
        "",
    );
    let mut base = common::gate_fixture_env();
    common::set_fixture_env(&mut base, "CARGO", ci::cargo());
    common::set_fixture_env(&mut base, "CARGO_HOME", &cargo_home);
    common::set_fixture_env(&mut base, "CARGO_TARGET_DIR", &target_dir);
    // test-scratch: one case owner: the environment map supplies this fixture's private root.
    common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &outer);
    common::set_gate_build_settings(&mut base);
    let mut ref_env = base.clone();
    common::set_fixture_env(&mut ref_env, ci::REQUIRE_ALL, "1");
    let ct = Command::new(ci::cargo())
        .args(["test", "--no-fail-fast", "--", "--show-output"])
        .current_dir(&repo)
        .env_clear()
        .envs(ref_env)
        .output()
        .unwrap();
    assert!(ct.status.success(), "{}", String::from_utf8_lossy(&ct.stderr));
    let read = |crate_name: &str| {
        let p = PathBuf::from(format!("{}-{crate_name}.txt", dump.display()));
        let s = std::fs::read_to_string(&p).unwrap_or_default();
        let _ = std::fs::remove_file(&p);
        let mut out = String::new();
        for l in s.lines() {
            out.push_str(crate_name);
            out.push(':');
            out.push_str(l);
            out.push('\n');
        }
        out
    };
    let cargo_dump = read("p") + &read("it");

    let mut gate_env = base;
    common::set_fixture_env(&mut gate_env, "CARGO_MANIFEST_DIR", repo.join("xtask"));
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["ci", "--quick", "--step", "test"])
        .current_dir(&repo)
        .env_clear()
        .envs(gate_env)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("ci: ok\n"), "{stdout}");
    let gate_dump = read("p") + &read("it");
    let parse = |s: &str| -> BTreeMap<String, String> {
        s.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect()
    };
    let (c, g) = (parse(&cargo_dump), parse(&gate_dump));
    let mut diffs = Vec::new();
    for k in c.keys().chain(g.keys()).collect::<std::collections::BTreeSet<_>>() {
        if c.get(k) != g.get(k) {
            diffs.push(format!("{k}: cargo={:?} gate={:?}", c.get(k), g.get(k)));
        }
    }
    assert!(diffs.is_empty(), "env differs from cargo's:\n{}", diffs.join("\n"));
}

/// WP-258 (Design 258r finding 1, kills "A0 or B gains `--tests`"):
/// an example that fails only at link time fails `cargo test` and fails
/// `xtask ci --step test` with `ci: FAILED (test)`.
#[test]
fn wp258_test_step_builds_what_cargo_test_builds() {
    let f = Fixture::empty("wp258-builds-examples");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    let empty_home = outer.join("empty_home");
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::create_dir_all(&empty_home).unwrap();
    wp258_real_workspace(
        &repo,
        &[(
            "p",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("src/lib.rs", "#[test]\nfn ok() { assert_eq!(1 + 1, 2); }\n"),
                (
                    "examples/bad.rs",
                    "unsafe extern \"C\" { fn nonexistent_symbol_wp258(); }\n\
                     fn main() { unsafe { nonexistent_symbol_wp258() }; }\n",
                ),
            ],
        )],
        "",
    );
    let (ref_out, gate_out) = wp258_run_ref_and_gate(
        &repo,
        &cargo_home,
        &empty_home,
        &target_dir,
        &outer,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        "test",
        &[],
        &[],
        None,
    );
    assert!(!ref_out.status.success(), "cargo test must fail on link-failing example");
    let gate_stdout = String::from_utf8_lossy(&gate_out.stdout);
    assert_eq!(gate_out.status.code(), Some(1), "gate must fail:\n{gate_stdout}");
    assert!(gate_stdout.contains("ci: FAILED (test)\n"), "{gate_stdout}");
}

/// WP-258 (Design 258r finding 4): a runner variable with words separated by
/// Unicode non-breaking space (`U+00A0`) is split by Cargo itself, runs
/// `marker.sh` with `--x`, and executes in deferred mode.
#[test]
fn wp258_runner_split_from_cargo() {
    let f = Fixture::empty("wp258-runner-nbsp");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    let empty_home = outer.join("empty_home");
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::create_dir_all(&empty_home).unwrap();
    let marker_log = outer.join("marker.log");
    let marker = outer.join("marker.sh");
    make_script(
        &marker,
        &format!("printf 'ARG1=%s\\n' \"$1\" >> '{}'\nshift\nexec \"$@\"\n", marker_log.display()),
    );

    wp258_real_workspace(
        &repo,
        &[(
            "p",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("src/lib.rs", "#[test]\nfn ok() { assert_eq!(2 + 2, 4); }\n"),
            ],
        )],
        "",
    );
    let runner_var = test_runner::runner_env_var(&host_target_triple());
    let nbsp_runner = format!("{}\u{00a0}--x", marker.display());
    let (ref_out, gate_out) = wp258_run_ref_and_gate(
        &repo,
        &cargo_home,
        &empty_home,
        &target_dir,
        &outer,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        "test",
        &[],
        &[(&runner_var, OsString::from(&nbsp_runner))],
        None,
    );
    let gate_stdout = String::from_utf8_lossy(&gate_out.stdout);
    let gate_stderr = String::from_utf8_lossy(&gate_out.stderr);
    assert!(ref_out.status.success(), "ref:\n{}", String::from_utf8_lossy(&ref_out.stderr));
    assert_eq!(gate_out.status.code(), Some(0), "stdout:\n{gate_stdout}\nstderr:\n{gate_stderr}");
    assert!(gate_stdout.contains("ci: ok\n"), "{gate_stdout}");
    assert!(
        !gate_stdout.contains("note: running through cargo, serially"),
        "U+00A0 runner must run deferred:\n{gate_stdout}"
    );
    assert!(
        gate_stdout.contains(&format!("runner={} --x)", marker.display())),
        "header must show cargo's split words:\n{gate_stdout}"
    );
    let log = std::fs::read_to_string(&marker_log).unwrap_or_default();
    assert!(log.lines().filter(|&l| l == "ARG1=--x").count() >= 2, "log:\n{log}");
}

/// WP-258 (Design 258r §9, kills "wrapper defers without writing record" and
/// "replay drops the last record / ignores a failing record's status").
#[test]
fn wp258_every_record_is_replayed() {
    let f = Fixture::empty("wp258-every-record");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    let empty_home = outer.join("empty_home");
    let markers = outer.join("markers");
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::create_dir_all(&empty_home).unwrap();
    std::fs::create_dir_all(&markers).unwrap();

    let z_fail_flag = outer.join("fail_z");
    wp258_real_workspace(
        &repo,
        &[(
            "p",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                (
                    "src/lib.rs",
                    &format!(
                        "#[test]\nfn t_lib() {{ std::fs::write(\"{}/lib\", \"1\").unwrap(); }}\n",
                        markers.display()
                    ),
                ),
                (
                    "tests/a_first.rs",
                    &format!(
                        "#[test]\nfn t_a() {{ std::fs::write(\"{}/a\", \"1\").unwrap(); }}\n",
                        markers.display()
                    ),
                ),
                (
                    "tests/z_last.rs",
                    &format!(
                        "#[test]\nfn t_z() {{\n\
                             std::fs::write(\"{}/z\", \"1\").unwrap();\n\
                             assert!(!std::path::Path::new(\"{}\").exists(), \"last binary failed\");\n\
                         }}\n",
                        markers.display(),
                        z_fail_flag.display()
                    ),
                ),
            ],
        )],
        "",
    );

    // 1. All 3 pass -> all 3 markers created, deferred, `ci: ok`.
    let (_, gate_ok) = wp258_run_ref_and_gate(
        &repo,
        &cargo_home,
        &empty_home,
        &target_dir,
        &outer,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        "test",
        &[],
        &[],
        None,
    );
    let stdout_ok = String::from_utf8_lossy(&gate_ok.stdout);
    assert_eq!(gate_ok.status.code(), Some(0), "{stdout_ok}");
    assert!(stdout_ok.contains("test: running 3 binaries"), "{stdout_ok}");
    for m in ["lib", "a", "z"] {
        assert!(markers.join(m).is_file(), "marker `{m}` not written (record dropped?)");
        std::fs::remove_file(markers.join(m)).unwrap();
    }

    // 2. Last binary (`z_last`) fails -> all 3 run, gate fails with `ci: FAILED (test)`.
    std::fs::write(&z_fail_flag, "1").unwrap();
    let (ref_fail, gate_fail) = wp258_run_ref_and_gate(
        &repo,
        &cargo_home,
        &empty_home,
        &target_dir,
        &outer,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        "test",
        &[],
        &[],
        None,
    );
    assert!(!ref_fail.status.success());
    let stdout_fail = String::from_utf8_lossy(&gate_fail.stdout);
    assert_eq!(gate_fail.status.code(), Some(1), "failing last record must fail:\n{stdout_fail}");
    assert!(stdout_fail.contains("ci: FAILED (test)\n"), "{stdout_fail}");
    for m in ["lib", "a", "z"] {
        assert!(markers.join(m).is_file(), "marker `{m}` missing on failing run");
    }
}

/// WP-258 (Design 258r §9, kills "`fallback` file ignored" and "relative
/// `<arg 1>` exec'ed anyway").
#[test]
fn wp258_relative_runner_falls_back_to_cargo() {
    let f = Fixture::empty("wp258-rel-runner");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    let empty_home = outer.join("empty_home");
    let rel_log = outer.join("rel.log");
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::create_dir_all(&empty_home).unwrap();
    wp258_real_workspace(
        &repo,
        &[(
            "p",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                (
                    "src/lib.rs",
                    "#[test]\nfn ok() { assert!(std::env::var_os(\"SLIP_CI_TEST_PLAN\").is_none()); }\n",
                ),
            ],
        )],
        "",
    );
    let rel = repo.join("rel.sh");
    let runner_var = test_runner::runner_env_var(&host_target_triple());

    // 1. Passing relative runner: wrapper requests fallback -> plain cargo test succeeds.
    make_script(&rel, &format!("echo \"REL:$1\" >> '{}'\nexec \"$@\"\n", rel_log.display()));
    let (ref_out, gate_out) = wp258_run_ref_and_gate(
        &repo,
        &cargo_home,
        &empty_home,
        &target_dir,
        &outer,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        "test",
        &[],
        &[(&runner_var, OsString::from("./rel.sh"))],
        None,
    );
    assert!(ref_out.status.success(), "{}", String::from_utf8_lossy(&ref_out.stderr));
    let stdout = String::from_utf8_lossy(&gate_out.stdout);
    let stderr = String::from_utf8_lossy(&gate_out.stderr);
    assert_eq!(gate_out.status.code(), Some(0), "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(
        stdout.contains("test: note: running through cargo, serially (relative runner path)"),
        "{stdout}"
    );
    assert!(stdout.contains("; cargo test)"), "{stdout}");
    assert!(stdout.contains("ci: ok\n"), "{stdout}");
    let logged = std::fs::read_to_string(&rel_log).unwrap_or_default();
    assert!(logged.lines().filter(|l| l.starts_with("REL:")).count() >= 2, "{logged}");

    // 2. Failing relative runner (exits 7): fallback plain run fails too.
    make_script(&rel, "exit 7\n");
    let (ref_fail, gate_fail) = wp258_run_ref_and_gate(
        &repo,
        &cargo_home,
        &empty_home,
        &target_dir,
        &outer,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        "test",
        &[],
        &[(&runner_var, OsString::from("./rel.sh"))],
        None,
    );
    assert!(!ref_fail.status.success());
    let stdout_f = String::from_utf8_lossy(&gate_fail.stdout);
    assert_eq!(gate_fail.status.code(), Some(1), "{stdout_f}");
    assert!(
        stdout_f.contains("test: note: running through cargo, serially (relative runner path)"),
        "{stdout_f}"
    );
    assert!(stdout_f.contains("ci: FAILED (test)\n"), "{stdout_f}");
}

fn normalise_doctest_path(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(idx) = rest.find("rustdoctest") {
        out.push_str(&rest[..idx]);
        out.push_str("rustdoctestXXXXXX");
        let after = &rest[idx + "rustdoctest".len()..];
        let skip = after.find('/').unwrap_or(after.len());
        rest = &after[skip..];
    }
    out.push_str(rest);
    out
}

/// WP-258 (Design 258r §9 C2, kills "environment not restored" and
/// "`--show-output` appended per binary again"):
/// a compiled printing test binary (lib, integration test, `harness = false`,
/// and doc test) and a compiled printing runner record exact `(argv, cwd, full
/// env)`. Under the reference command and under the gate — in deferred mode
/// (with and without runner) AND in plain mode — every record is equal with
/// ZERO exceptions list.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "exact process-view differential across 4 targets and 3 modes"
)]
fn wp258_test_processes_see_what_cargo_gives() {
    struct ProcMode<'a> {
        label: &'a str,
        xtask_bin: &'a Path,
        runner: Option<(&'a str, String)>,
        expect_deferred: bool,
    }
    let f = Fixture::empty("wp258-proc-view");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    let empty_home = outer.join("empty_home");
    let dump_dir = outer.join("dumps");
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::create_dir_all(&empty_home).unwrap();
    std::fs::create_dir_all(&dump_dir).unwrap();

    // Compile a standalone Rust printing runner (zero shell, zero PWD/SHLVL).
    let runner_src = outer.join("print_runner.rs");
    let runner_bin = outer.join("print_runner");
    std::fs::write(
        &runner_src,
        format!(
            "use std::os::unix::process::CommandExt as _;\n\
             fn main() {{\n\
                 let args: Vec<String> = std::env::args().collect();\n\
                 let tag = &args[1];\n\
                 let prog = &args[2];\n\
                 let rest = &args[3..];\n\
                 let mut out = String::new();\n\
                 out.push_str(&format!(\"CWD={{}}\\n\", std::env::current_dir().unwrap().display()));\n\
                 out.push_str(&format!(\"ARGV={{:?}}\\n\", &args));\n\
                 let mut env: Vec<(String, String)> = std::env::vars().collect();\n\
                 env.sort();\n\
                 for (k, v) in env {{ out.push_str(&format!(\"ENV:{{k}}={{v}}\\n\")); }}\n\
                 let kind = if prog.contains(\"/deps/p-\") {{ \"lib\" }}\n\
                     else if prog.contains(\"/deps/it-\") {{ \"it\" }}\n\
                     else if prog.contains(\"/deps/custom-\") {{ \"custom\" }}\n\
                     else if prog.contains(\"rustdoctest\") {{ \"doc\" }}\n\
                     else {{ \"other\" }};\n\
                 std::fs::write(format!(\"{}/runner-{{tag}}-{{kind}}.txt\"), out).unwrap();\n\
                 let err = std::process::Command::new(prog).args(rest).exec();\n\
                 panic!(\"exec {{prog}} failed: {{err}}\");\n\
             }}\n",
            dump_dir.display()
        ),
    )
    .unwrap();
    let rustc_st = Command::new("rustc")
        .args(["--edition=2024", "-o"])
        .arg(&runner_bin)
        .arg(&runner_src)
        .status()
        .expect("compile print_runner with rustc");
    assert!(rustc_st.success(), "rustc failed to build print_runner");

    let dump_snippet = |kind: &str| {
        format!(
            "let mut out = String::new();\n\
             out.push_str(&format!(\"CWD={{}}\\n\", std::env::current_dir().unwrap().display()));\n\
             let args: Vec<String> = std::env::args().collect();\n\
             out.push_str(&format!(\"ARGV={{:?}}\\n\", args));\n\
             let mut env: Vec<(String, String)> = std::env::vars().collect();\n\
             env.sort();\n\
             for (k, v) in env {{ out.push_str(&format!(\"ENV:{{k}}={{v}}\\n\")); }}\n\
             std::fs::write(\"{}/{kind}.txt\", out).unwrap();\n",
            dump_dir.display()
        )
    };

    let lib_rs = format!(
        "/// ```\n\
         /// {}\n\
         /// ```\n\
         pub fn doc_item() {{}}\n\
         #[test]\nfn record_lib() {{\n\
             {}\n\
         }}\n",
        dump_snippet("doc").replace('\n', "\n/// "),
        dump_snippet("lib")
    );
    let it_rs = format!("#[test]\nfn record_it() {{\n{}\n}}\n", dump_snippet("it"));
    let custom_rs = format!("fn main() {{\n{}\n}}\n", dump_snippet("custom"));

    wp258_real_workspace(
        &repo,
        &[(
            "p",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"p\"\nversion = \"1.2.3\"\nedition = \"2024\"\n\
                     links = \"pview\"\n\
                     [[test]]\nname = \"custom\"\nharness = false\n",
                ),
                (
                    "build.rs",
                    "fn main() {\n\
                         println!(\"cargo:rustc-env=FROM_BUILD=pv\");\n\
                         println!(\"cargo:rustc-env=CARGO_PKG_NAME=ignored_by_cargo\");\n\
                     }\n",
                ),
                ("src/lib.rs", &lib_rs),
                ("tests/it.rs", &it_rs),
                ("tests/custom.rs", &custom_rs),
            ],
        )],
        "",
    );

    let space_dir = outer.join("with space");
    std::fs::create_dir_all(&space_dir).unwrap();
    let space_xtask = space_dir.join("xtask");
    std::fs::copy(env!("CARGO_BIN_EXE_xtask"), &space_xtask).unwrap();
    std::fs::set_permissions(&space_xtask, std::fs::Permissions::from_mode(0o755)).unwrap();

    let runner_var = test_runner::runner_env_var(&host_target_triple());
    let modes = [
        ProcMode {
            label: "deferred-no-runner",
            xtask_bin: Path::new(env!("CARGO_BIN_EXE_xtask")),
            runner: None,
            expect_deferred: true,
        },
        ProcMode {
            label: "deferred-with-runner",
            xtask_bin: Path::new(env!("CARGO_BIN_EXE_xtask")),
            runner: Some(("def", format!("{} def", runner_bin.display()))),
            expect_deferred: true,
        },
        ProcMode {
            label: "plain-with-runner",
            xtask_bin: &space_xtask,
            runner: Some(("pln", format!("{} pln", runner_bin.display()))),
            expect_deferred: false,
        },
    ];

    let read_all_dumps = |tag_opt: Option<&str>| -> BTreeMap<String, String> {
        let mut names = vec![
            "lib.txt".to_owned(),
            "it.txt".to_owned(),
            "custom.txt".to_owned(),
            "doc.txt".to_owned(),
        ];
        if let Some(tag) = tag_opt {
            for kind in ["lib", "it", "custom", "doc"] {
                names.push(format!("runner-{tag}-{kind}.txt"));
            }
        }
        let mut map = BTreeMap::new();
        for name in names {
            let p = dump_dir.join(&name);
            let raw = std::fs::read_to_string(&p)
                .unwrap_or_else(|e| panic!("missing dump {}: {e}", p.display()));
            std::fs::remove_file(&p).unwrap();
            let norm = if name.contains("doc") { normalise_doctest_path(&raw) } else { raw };
            map.insert(name, norm);
        }
        map
    };

    for ProcMode { label, xtask_bin, runner: runner_opt, expect_deferred } in &modes {
        let label = *label;
        let xtask_bin = *xtask_bin;
        let expect_deferred = *expect_deferred;
        let extra: Vec<(&str, OsString)> = match runner_opt {
            Some((_, val)) => vec![(&runner_var, OsString::from(val))],
            None => Vec::new(),
        };
        let tag = runner_opt.as_ref().map(|(t, _)| *t);

        let mut base = common::gate_fixture_env();
        common::set_fixture_env(&mut base, "CARGO", ci::cargo());
        common::set_fixture_env(&mut base, "CARGO_HOME", &cargo_home);
        common::set_fixture_env(&mut base, "HOME", &empty_home);
        common::set_fixture_env(&mut base, "CARGO_TARGET_DIR", &target_dir);
        // test-scratch: one case owner: the environment map supplies this fixture's private root.
        common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &outer);
        common::remove_fixture_env(&mut base, "CARGO_BUILD_TARGET");
        common::set_gate_build_settings(&mut base);
        for (k, v) in &extra {
            common::set_fixture_env(&mut base, k, v);
        }

        let mut ref_env = base.clone();
        common::set_fixture_env(&mut ref_env, ci::REQUIRE_ALL, "1");
        let ref_out = Command::new(ci::cargo())
            .args(["test", "--no-fail-fast", "--", "--show-output"])
            .current_dir(&repo)
            .env_clear()
            .envs(ref_env)
            .output()
            .unwrap();
        assert!(
            ref_out.status.success(),
            "{label} ref failed:\n{}",
            String::from_utf8_lossy(&ref_out.stderr)
        );
        let ref_dumps = read_all_dumps(tag);

        let mut gate_env = base;
        common::set_fixture_env(&mut gate_env, "CARGO_MANIFEST_DIR", repo.join("xtask"));
        let gate_out = Command::new(xtask_bin)
            .args(["ci", "--quick", "--step", "test"])
            .current_dir(&repo)
            .env_clear()
            .envs(gate_env)
            .output()
            .unwrap();
        let gate_stdout = String::from_utf8_lossy(&gate_out.stdout);
        let gate_stderr = String::from_utf8_lossy(&gate_out.stderr);
        assert_eq!(
            gate_out.status.code(),
            Some(0),
            "{label} gate failed:\nstdout:\n{gate_stdout}\nstderr:\n{gate_stderr}"
        );
        if expect_deferred {
            assert!(
                !gate_stdout.contains("note: running through cargo, serially"),
                "{label} must run deferred:\n{gate_stdout}"
            );
        } else {
            assert!(
                gate_stdout.contains("note: running through cargo, serially"),
                "{label} must run plain:\n{gate_stdout}"
            );
        }
        let gate_dumps = read_all_dumps(tag);

        assert_eq!(ref_dumps.len(), gate_dumps.len(), "{label}");
        for (name, ref_text) in &ref_dumps {
            let gate_text = gate_dumps.get(name).expect("same keys");
            assert_eq!(
                gate_text, ref_text,
                "{label}/{name}: process view differs from reference `cargo test`!\n--- ref ---\n{ref_text}\n--- gate ---\n{gate_text}"
            );
        }
    }
}

/// WP-258 FR3 WA-1 (kills re-introducing `find_bare_program_on_path`):
/// a bare runner name on a relative `PATH` entry (`tools:<abs>:$PATH`) OR an
/// empty `PATH` entry (`:<abs>:$PATH` and `empty_dir::<abs>:$PATH`) is resolved
/// from the test binary's working directory (the package directory), matching
/// real `cargo test` in deferred mode.
#[test]
fn wp258_bare_runner_path_resolved_from_record_cwd() {
    let f = Fixture::empty("wp258-bare-relpath");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("ws");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    let empty_home = outer.join("empty_home");
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::create_dir_all(&empty_home).unwrap();

    wp258_real_workspace(
        &repo,
        &[(
            "p",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("src/lib.rs", "#[test]\nfn bad() { panic!(\"fails\"); }\n"),
            ],
        )],
        "",
    );
    // Relative-entry scripts: package's `tools/zzmarker.sh` runs the failing
    // test; nothing exists at `<repo>/tools/zzmarker.sh`, while later on PATH
    // `<abs>/zzmarker.sh` exits 0. A gate that pre-searches PATH from `<repo>`
    // misses `p/tools/zzmarker.sh`, picks `<abs>/zzmarker.sh`, and wrongly passes.
    make_script(&repo.join("p/tools/zzmarker.sh"), "exec \"$@\"\n");
    make_script(&outer.join("abs/zzmarker.sh"), "exit 0\n");
    // Empty-entry scripts: package's `./zzempty.sh` runs the failing test;
    // nothing exists at `<repo>/zzempty.sh`, while `<abs>/zzempty.sh` exits 0.
    make_script(&repo.join("p/zzempty.sh"), "exec \"$@\"\n");
    make_script(&outer.join("abs/zzempty.sh"), "exit 0\n");
    std::fs::create_dir_all(repo.join("p/empty_dir")).unwrap();

    let runner_var = test_runner::runner_env_var(&host_target_triple());
    let cases = [
        ("relative-path-entry", "zzmarker.sh", format!("tools:{}:", outer.join("abs").display())),
        ("leading-empty-path-entry", "zzempty.sh", format!(":{}:", outer.join("abs").display())),
        (
            "interior-empty-path-entry",
            "zzempty.sh",
            format!("empty_dir::{}:", outer.join("abs").display()),
        ),
    ];
    for (label, runner_name, prefix) in cases {
        let (ref_out, gate_out) = wp258_run_ref_and_gate_path(
            &repo,
            &cargo_home,
            &empty_home,
            &target_dir,
            &outer,
            Path::new(env!("CARGO_BIN_EXE_xtask")),
            "test",
            &[],
            &[(&runner_var, OsString::from(runner_name))],
            PathAdj::PrependRaw(&prefix),
        );
        let gate_stdout = String::from_utf8_lossy(&gate_out.stdout);
        let gate_stderr = String::from_utf8_lossy(&gate_out.stderr);
        assert!(
            !ref_out.status.success(),
            "{label}: reference cargo test must fail (package-local runner runs failing test)"
        );
        assert_eq!(
            gate_out.status.success(),
            ref_out.status.success(),
            "{label}: verdict mismatch!\n--- gate stdout ---\n{gate_stdout}\n--- gate stderr ---\n{gate_stderr}"
        );
        assert!(
            !gate_stdout.contains("note: running through cargo, serially")
                && gate_stdout.contains("test: running "),
            "{label}: must run deferred:\n{gate_stdout}"
        );
        assert!(gate_stdout.contains("ci: FAILED (test)\n"), "{label}:\n{gate_stdout}");
    }
}

/// WP-258 FR3 MF-2 (kills re-introducing `find_bare_program_on_path`):
/// a bare runner name on `PATH` receives Cargo's exact `argv[0]` (`zzargv0`),
/// NOT a pre-resolved `/.../bin/zzargv0`.
#[test]
fn wp258_replay_argv0_is_cargos() {
    let f = Fixture::empty("wp258-argv0");
    let outer = f.root().canonicalize().unwrap();
    let log = outer.join("argv0.log");
    let src = outer.join("zzargv0.rs");
    let bin_dir = outer.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    std::fs::write(
        &src,
        format!(
            "use std::io::Write;\n\
             fn main() {{\n\
                 let a: Vec<String> = std::env::args().collect();\n\
                 let mut f = std::fs::OpenOptions::new().append(true).create(true).open({:?}).unwrap();\n\
                 writeln!(f, \"{{}}\", a[0]).unwrap();\n\
                 let st = std::process::Command::new(&a[1]).args(&a[2..]).status().unwrap();\n\
                 std::process::exit(st.code().unwrap_or(1));\n\
             }}\n",
            log.display().to_string()
        ),
    )
    .unwrap();
    let st = Command::new("rustc")
        .args(["--edition", "2024", "-o"])
        .arg(bin_dir.join("zzargv0"))
        .arg(&src)
        .status()
        .unwrap();
    assert!(st.success(), "rustc failed to compile zzargv0");

    let repo = outer.join("ws");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    let empty_home = outer.join("empty_home");
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::create_dir_all(&empty_home).unwrap();
    wp258_real_workspace(
        &repo,
        &[(
            "p",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("src/lib.rs", "#[test]\nfn ok() {}\n"),
            ],
        )],
        "",
    );
    let runner_var = test_runner::runner_env_var(&host_target_triple());
    let (ref_out, gate_out) = wp258_run_ref_and_gate(
        &repo,
        &cargo_home,
        &empty_home,
        &target_dir,
        &outer,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        "test",
        &[],
        &[(&runner_var, OsString::from("zzargv0"))],
        Some(&bin_dir),
    );
    let gate_stdout = String::from_utf8_lossy(&gate_out.stdout);
    assert!(ref_out.status.success(), "{}", String::from_utf8_lossy(&ref_out.stderr));
    assert_eq!(gate_out.status.code(), Some(0), "{gate_stdout}");
    assert!(
        !gate_stdout.contains("note: running through cargo, serially")
            && gate_stdout.contains("test: running "),
        "must run deferred:\n{gate_stdout}"
    );
    let lines: Vec<String> =
        std::fs::read_to_string(&log).unwrap().lines().map(str::to_owned).collect();
    assert!(lines.len() >= 2, "expected both ref and gate runner invocations: {lines:?}");
    assert!(
        lines.iter().all(|l| l == "zzargv0"),
        "argv[0] seen by bare runner must be `zzargv0` (not resolved path): {lines:?}"
    );
}

/// WP-258 FR3 N-6 (kills removing `SLIP_REQUIRE_ALL=1` from `query_metadata`):
/// every Cargo command of the `test` and `kiln` steps — including
/// `cargo metadata --no-deps --format-version 1` — runs with
/// `SLIP_REQUIRE_ALL=1` set.
#[test]
fn wp258_query_metadata_sets_slip_require_all() {
    let f = Fixture::new("wp258-meta-req-all");
    let outer = f.root().canonicalize().unwrap();
    let seen_log = outer.join("meta_req.log");
    let test_bin = outer.join("bins/alpha");
    make_script(&test_bin, "echo 'test result: ok. 1 passed; 0 failed'\n");
    let meta_json = outer.join("meta.json");
    std::fs::write(
        &meta_json,
        format!(
            r#"{{"target_directory":"{}","packages":[{{"id":"pkg-a","name":"a","version":"0.1.0","manifest_path":"{}/a/Cargo.toml","targets":[]}}]}}"#,
            outer.join("target").display(),
            outer.display()
        ),
    )
    .unwrap();
    let artifacts_json = outer.join("artifacts.json");
    std::fs::write(
        &artifacts_json,
        format!(
            "{{\"reason\":\"compiler-artifact\",\"package_id\":\"pkg-a\",\
              \"manifest_path\":\"{}/a/Cargo.toml\",\
              \"target\":{{\"kind\":[\"lib\"],\"name\":\"a\",\"src_path\":\"{}/a/src/lib.rs\"}},\
              \"profile\":{{\"test\":true,\"debug_assertions\":true,\
              \"overflow_checks\":true,\"opt_level\":\"0\"}},\"executable\":\"{}\"}}\n\
              {{\"reason\":\"build-finished\",\"success\":true}}\n",
            outer.display(),
            outer.display(),
            test_bin.display()
        ),
    )
    .unwrap();

    let fake_cargo = write_cargo_script(
        &f,
        "bin/fake-cargo-meta",
        &format!(
            "if [ \"$1\" = metadata ]; then\n\
               printf 'metadata SLIP_REQUIRE_ALL=%s\\n' \"${{SLIP_REQUIRE_ALL-unset}}\" >> '{}'\n\
               cat '{}'\n\
               exit 0\n\
             fi\n\
             if [ \"$1\" = clippy ]; then\n\
               cat '{artifacts}'\n\
               exit 0\n\
             fi\n\
             if [ \"$1\" = test ] && [ \"$2\" = --no-run ] && [ \"$3\" = --message-format=json-render-diagnostics ]; then\n\
               cat '{}'\n\
               exit 0\n\
             fi\n\
             exit 0\n",
            seen_log.display(),
            meta_json.display(),
            artifacts_json.display(),
            artifacts = artifacts_json.display(),
        ),
    );

    let mut base = common::gate_fixture_env();
    common::set_fixture_env(&mut base, "CARGO", &fake_cargo);
    common::set_fixture_env(&mut base, "CARGO_MANIFEST_DIR", outer.join("xtask"));
    // test-scratch: one case owner: the environment map supplies this fixture's private root.
    common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &outer);
    common::remove_fixture_env(&mut base, ci::REQUIRE_ALL);
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["ci", "--step", "test", "--step", "kiln"])
        .current_dir(&outer)
        .env_clear()
        .envs(base)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "stdout:\n{stdout}\nstderr:\n{stderr}");
    let log = std::fs::read_to_string(&seen_log).unwrap();
    let hits: Vec<&str> = log.lines().collect();
    assert_eq!(
        hits,
        // The re-entry snapshot resolves its location before any step.
        // The Kiln toolchain probe and kiln Clippy each read workspace
        // metadata outside the test build. Test and kiln then query it
        // with their own test environment.
        vec![
            "metadata SLIP_REQUIRE_ALL=unset",
            "metadata SLIP_REQUIRE_ALL=unset",
            "metadata SLIP_REQUIRE_ALL=1",
            "metadata SLIP_REQUIRE_ALL=unset",
            "metadata SLIP_REQUIRE_ALL=1"
        ],
        "both test and kiln must pass SLIP_REQUIRE_ALL=1 to cargo metadata: {log}"
    );
}

/// WP-258 FR3 N-6 (pins `spec/harness.md` §2 R3): replayed test binaries
/// receive `/dev/null` (`Stdio::null()`) on stdin so concurrent binaries never
/// race on or steal bytes from the gate's stdin.
#[test]
fn wp258_replayed_tests_get_null_stdin() {
    let f = Fixture::empty("wp258-null-stdin");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    let empty_home = outer.join("empty_home");
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::create_dir_all(&empty_home).unwrap();
    wp258_real_workspace(
        &repo,
        &[(
            "p",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                (
                    "src/lib.rs",
                    "use std::io::Read as _;\n\
                     #[test]\nfn stdin_is_eof() {\n\
                         let mut buf = Vec::new();\n\
                         std::io::stdin().read_to_end(&mut buf).unwrap();\n\
                         assert!(buf.is_empty(), \"expected /dev/null EOF on stdin, got {:?}\", buf);\n\
                     }\n",
                ),
            ],
        )],
        "",
    );

    let mut base = common::gate_fixture_env();
    common::set_fixture_env(&mut base, "CARGO", ci::cargo());
    common::set_fixture_env(&mut base, "CARGO_HOME", &cargo_home);
    common::set_fixture_env(&mut base, "HOME", &empty_home);
    common::set_fixture_env(&mut base, "CARGO_TARGET_DIR", &target_dir);
    // test-scratch: one case owner: the environment map supplies this fixture's private root.
    common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &outer);
    common::set_fixture_env(&mut base, "CARGO_MANIFEST_DIR", repo.join("xtask"));
    common::remove_fixture_env(&mut base, "CARGO_BUILD_TARGET");

    let mut child = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["ci", "--quick", "--step", "test"])
        .current_dir(&repo)
        .env_clear()
        .envs(base)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"gate-stdin-must-not-reach-replayed-test\n").unwrap();
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("test: running 1 binary"), "must run deferred:\n{stdout}");
    assert!(stdout.contains("ci: ok\n"), "{stdout}");
}

/// WP-258 FR3 variant probes (bug class: program-name resolution):
/// 1. Runner given as `./x` (relative with a slash -> plain fallback -> matches Cargo).
/// 2. Runner given as bare `x` with `PATH` unset (missing bare name + `/bin` name).
/// 3. Runner given as a symlink (both path-to-symlink and bare name resolving to symlink).
/// 4. Runner given as a bare name resolving to different executables on the
///    record's `PATH` (where Cargo/rustup prepends `$CARGO_HOME/bin`) vs the
///    gate's `PATH`.
#[test]
#[allow(clippy::too_many_lines, reason = "four FR3 program-name resolution variant probes")]
fn wp258_variant_program_name_resolution() {
    let f = Fixture::empty("wp258-prog-variants");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    let empty_home = outer.join("empty_home");
    std::fs::create_dir_all(cargo_home.join("bin")).unwrap();
    std::fs::create_dir_all(&empty_home).unwrap();
    wp258_real_workspace(
        &repo,
        &[(
            "p",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("src/lib.rs", "#[test]\nfn ok() { assert_eq!(1 + 1, 2); }\n"),
            ],
        )],
        "",
    );

    // Pre-build once (both workspace tests and `xtask` stub) so the `PATH`-unset
    // case exercises pure test execution without invoking `cc`.
    let pre_out = real_cargo_ci(&repo, &cargo_home, &target_dir, &outer, &["test"]);
    assert_eq!(
        pre_out.status.code(),
        Some(0),
        "prebuild failed:\n{}\n{}",
        String::from_utf8_lossy(&pre_out.stdout),
        String::from_utf8_lossy(&pre_out.stderr)
    );

    let runner_var = test_runner::runner_env_var(&host_target_triple());

    // Probe 1: runner given as `./x` (relative with slash -> plain fallback).
    make_script(&repo.join("ok.sh"), "exec \"$@\"\n");
    make_script(&repo.join("fail.sh"), "exit 5\n");
    for (tag, val, want_ok) in [("rel-ok", "./ok.sh", true), ("rel-fail", "./fail.sh", false)] {
        let (ref_out, gate_out) = wp258_run_ref_and_gate(
            &repo,
            &cargo_home,
            &empty_home,
            &target_dir,
            &outer,
            Path::new(env!("CARGO_BIN_EXE_xtask")),
            "test",
            &[],
            &[(&runner_var, OsString::from(val))],
            None,
        );
        let gate_stdout = String::from_utf8_lossy(&gate_out.stdout);
        assert_eq!(ref_out.status.success(), want_ok, "{tag} ref");
        assert_eq!(gate_out.status.success(), ref_out.status.success(), "{tag}:\n{gate_stdout}");
        assert!(
            gate_stdout.contains("note: running through cargo, serially (relative runner path)"),
            "{tag}: expected plain fallback:\n{gate_stdout}"
        );
    }

    // Probe 2: runner given as bare `x` with `PATH` unset.
    // Resolve absolute `CARGO` and `RUSTC` first so Cargo itself can start with
    // `PATH` unset.
    let path_now = std::env::var_os("PATH").unwrap_or_default();
    let find_abs = |prog: &str| -> PathBuf {
        let p = Path::new(prog);
        if p.is_absolute() {
            return p.to_path_buf();
        }
        std::env::split_paths(&path_now)
            .map(|d| d.join(prog))
            .find(|c| c.is_file())
            .unwrap_or_else(|| panic!("cannot find `{prog}` on PATH"))
    };
    let abs_cargo = find_abs(&ci::cargo().to_string_lossy());
    let abs_rustc = find_abs("rustc");
    // Place a decoy script in package cwd to confirm neither Cargo nor gate runs
    // cwd when `PATH` is unset.
    make_script(&repo.join("p/wp258-missing-x"), "exit 0\n");
    for (tag, bare_runner) in
        [("unset-path-missing", "wp258-missing-x"), ("unset-path-true", "true")]
    {
        let (ref_out, gate_out) = wp258_run_ref_and_gate_path(
            &repo,
            &cargo_home,
            &empty_home,
            &target_dir,
            &outer,
            Path::new(env!("CARGO_BIN_EXE_xtask")),
            "test",
            &[],
            &[
                ("CARGO", abs_cargo.as_os_str().to_os_string()),
                ("RUSTC", abs_rustc.as_os_str().to_os_string()),
                (&runner_var, OsString::from(bare_runner)),
            ],
            PathAdj::Unset,
        );
        let gate_stdout = String::from_utf8_lossy(&gate_out.stdout);
        let gate_stderr = String::from_utf8_lossy(&gate_out.stderr);
        assert_eq!(
            gate_out.status.success(),
            ref_out.status.success(),
            "{tag}: PATH-unset verdict mismatch (ref_ok={}):\n--- ref stderr ---\n{}\n--- gate stdout ---\n{gate_stdout}\n--- gate stderr ---\n{gate_stderr}",
            ref_out.status.success(),
            String::from_utf8_lossy(&ref_out.stderr)
        );
    }

    // Probe 3: runner given as a symlink (both path-to-symlink and bare name
    // resolving to symlink on `PATH`), tested with both passing and failing targets.
    let target_ok = outer.join("sym-targets/real-ok.sh");
    let target_fail = outer.join("sym-targets/real-fail.sh");
    make_script(&target_ok, "exec \"$@\"\n");
    make_script(&target_fail, "exit 6\n");
    let sym_bin = outer.join("sym-bin");
    std::fs::create_dir_all(&sym_bin).unwrap();
    let sym_ok = sym_bin.join("wp258-sym-ok");
    let sym_fail = sym_bin.join("wp258-sym-fail");
    std::os::unix::fs::symlink(&target_ok, &sym_ok).unwrap();
    std::os::unix::fs::symlink(&target_fail, &sym_fail).unwrap();
    for (tag, val, prepend, want_ok) in [
        ("sym-abs-ok", sym_ok.as_os_str().to_os_string(), None, true),
        ("sym-abs-fail", sym_fail.as_os_str().to_os_string(), None, false),
        ("sym-bare-ok", OsString::from("wp258-sym-ok"), Some(sym_bin.as_path()), true),
        ("sym-bare-fail", OsString::from("wp258-sym-fail"), Some(sym_bin.as_path()), false),
    ] {
        let (ref_out, gate_out) = wp258_run_ref_and_gate(
            &repo,
            &cargo_home,
            &empty_home,
            &target_dir,
            &outer,
            Path::new(env!("CARGO_BIN_EXE_xtask")),
            "test",
            &[],
            &[(&runner_var, val)],
            prepend,
        );
        let gate_stdout = String::from_utf8_lossy(&gate_out.stdout);
        assert_eq!(ref_out.status.success(), want_ok, "{tag} ref");
        assert_eq!(gate_out.status.success(), ref_out.status.success(), "{tag}:\n{gate_stdout}");
        assert!(
            !gate_stdout.contains("note: running through cargo, serially")
                && gate_stdout.contains("test: running "),
            "{tag}: symlink runner must run deferred:\n{gate_stdout}"
        );
    }

    // Probe 4: bare runner name resolving to DIFFERENT executables on the
    // record's `PATH` vs the gate's `PATH`.
    // When `$CARGO_HOME/bin` is not already on the gate's `PATH`, Cargo/rustup
    // prepends `$CARGO_HOME/bin` to the child's `PATH` (captured in the record).
    // Placing a failing `wp258-diff-path` in `$CARGO_HOME/bin` and a passing one
    // in `<gate_bin>` (on the gate's `PATH`) verifies the gate resolves bare
    // names on the record's `PATH`, NOT the gate's `PATH`!
    let gate_bin = outer.join("gate-bin");
    make_script(&gate_bin.join("wp258-diff-path"), "exit 0\n");
    make_script(&cargo_home.join("bin/wp258-diff-path"), "exit 8\n");
    let (ref_out, gate_out) = wp258_run_ref_and_gate(
        &repo,
        &cargo_home,
        &empty_home,
        &target_dir,
        &outer,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        "test",
        &[],
        &[(&runner_var, OsString::from("wp258-diff-path"))],
        Some(&gate_bin),
    );
    let gate_stdout = String::from_utf8_lossy(&gate_out.stdout);
    assert_eq!(
        gate_out.status.success(),
        ref_out.status.success(),
        "record-vs-gate PATH mismatch (ref_ok={}):\n{gate_stdout}",
        ref_out.status.success()
    );
    assert!(
        !gate_stdout.contains("note: running through cargo, serially")
            && gate_stdout.contains("test: running "),
        "diff-path must run deferred:\n{gate_stdout}"
    );
}

/// The functions of `xtask/src` that may split words: WP-275's, which split
/// libtest's `test result:` line and `/proc/<pid>/task/<tid>/children`.
const SPLIT_OK: &[(&str, &str)] =
    &[("test_runner.rs", "libtest_counted"), ("test_runner.rs", "sample")];

/// WP-258 (Design 258r §9 C1 + FR3 WA-1 removal pins): source greps over
/// `xtask/src` proving the test step holds no model of Cargo AND no custom
/// `PATH` search / `which`-like executable resolution.
#[test]
#[allow(clippy::too_many_lines, reason = "one source pin per removed cargo model")]
fn wp258_test_step_holds_no_model_of_cargo() {
    let root = xtask::repo_root();
    let src_dir = root.join("xtask/src");
    let read_src = |rel: &str| std::fs::read_to_string(src_dir.join(rel)).unwrap();

    let ci_rs = read_src("ci.rs");
    let tr_rs = read_src("test_runner.rs");
    let exec_rs = read_src("ci_env_exec.rs");

    // 1. Deleted Cargo-model & path-search identifiers absent from `xtask/src/*.rs`.
    let banned_anywhere = [
        "TomlScanner",
        "scan_cargo_config",
        "find_cargo_configs",
        "parse_runner",
        "resolve_runner",
        "config_has_target_runner",
        "expected_test_targets",
        "verify_specs_match_metadata",
        "verify_results_match_expected",
        "has_doctest_targets",
        "format_skipped_features_note",
        "find_bare_program_on_path",
    ];
    for entry in std::fs::read_dir(&src_dir).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&p).unwrap();
            for pat in banned_anywhere {
                assert!(
                    !text.contains(pat),
                    "{} must not contain deleted symbol `{pat}`",
                    p.display()
                );
            }
        }
    }

    // 2. No runner is split into words: zero `split_ascii_whitespace` or
    // `split_whitespace` in ci.rs / test_runner.rs / ci_env_exec.rs, except
    // in the two functions WP-275 brought from main, which split libtest's
    // `test result:` line (`libtest_counted`) and `/proc/<pid>/task/<tid>/
    // children` (`TreeSampler::sample`), never a runner or a path.
    for (name, text) in
        [("ci.rs", &ci_rs), ("test_runner.rs", &tr_rs), ("ci_env_exec.rs", &exec_rs)]
    {
        let mut current_fn = "";
        for line in text.lines() {
            if let Some(i) = line.find("fn ") {
                let rest = &line[i + 3..];
                if let Some(end) = rest.find(['(', '<']) {
                    current_fn = rest[..end].trim();
                }
            }
            for pat in ["split_ascii_whitespace", "split_whitespace"] {
                if line.contains(pat) {
                    assert!(
                        SPLIT_OK.contains(&(name, current_fn)),
                        "{name} ({current_fn}) must not contain `{pat}`: {line}"
                    );
                }
            }
        }
    }

    // 3. Test step (`run_test_step` + its helpers in `ci.rs`) contains no Cargo
    //    selection flags, no `rustc`/`-vV`, and no `PATH`-searching helpers.
    let test_step_start =
        ci_rs.find("fn build_override_env(").expect("build_override_env in ci.rs");
    let test_step_end = ci_rs.find("fn save_step_times(").expect("save_step_times in ci.rs");
    let test_step_src = &ci_rs[test_step_start..test_step_end];
    for flag in [
        "\"--tests\"",
        "\"--doc\"",
        "\"--lib\"",
        "\"--bins\"",
        "\"--examples\"",
        "\"--all-targets\"",
        "target_triple",
        "rustc",
        "-vV",
        "split_paths",
        "find_on_path",
        "is_executable_file",
    ] {
        assert!(!test_step_src.contains(flag), "test step source must not contain `{flag}`");
    }

    // 4. `target_triple_with_env` in `ci.rs` is called ONLY inside `ci_env_probe_env`.
    let triple_calls: Vec<usize> =
        ci_rs.match_indices("target_triple_with_env").map(|(i, _)| i).collect();
    assert_eq!(
        triple_calls.len(),
        1,
        "expected exactly 1 target_triple_with_env call in ci.rs (ci_env_probe_env)"
    );
    let probe_start = ci_rs.find("fn ci_env_probe_env(").unwrap();
    let probe_end = ci_rs.find("fn probe_cargo_env(").unwrap();
    assert!(
        (probe_start..probe_end).contains(&triple_calls[0]),
        "target_triple_with_env must only be called from ci_env_probe_env"
    );

    // 5. `ci-run-test` (`run_test_main` in `ci_env_exec.rs`) contains no `join(`
    //    and no `PATH`-searching (`split_paths`, `is_executable_file`, `find_on_path`).
    let run_test_start = exec_rs.find("pub fn run_test_main(").unwrap();
    for pat in ["join(", "split_paths", "is_executable_file", "find_on_path"] {
        assert!(!exec_rs[run_test_start..].contains(pat), "ci-run-test must not contain `{pat}`");
    }

    // 6. FR3 WA-1 pin: `test_runner.rs` contains no `PATH` search or `which`-like
    //    resolution outside `target_triple_with_env` (used only by `ci-env` entry probe).
    let tte_start = tr_rs.find("pub fn target_triple_with_env(").unwrap();
    let tte_end = tr_rs.find("pub(crate) fn is_executable_file(").unwrap();
    for pat in ["split_paths", "find_on_path"] {
        for (idx, _) in tr_rs.match_indices(pat) {
            assert!(
                (tte_start..tte_end).contains(&idx),
                "test_runner.rs must not search PATH (`{pat}`) outside target_triple_with_env"
            );
        }
    }
    let exec_fn_start = tr_rs.find("fn execute_one(").unwrap();
    let exec_fn_end = tr_rs.find("fn status_failure(").unwrap();
    for pat in ["split_paths", "is_executable_file", "find_on_path"] {
        assert!(
            !tr_rs[exec_fn_start..exec_fn_end].contains(pat),
            "execute_one must pass spec.executable unchanged to Command::new (found `{pat}`)"
        );
    }
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let p = entry.unwrap().path();
        if p.is_dir() {
            collect_rs_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
}

/// WP-258 (Design 258r §6 C4 + FR3 N-5 tripwire): scans EVERY `.rs` file under
/// `xtask/tests/` to verify tests build their toolchain environment from
/// `common::gate_fixture_env()` rather than hand-building `CARGO_HOME` /
/// `RUSTUP_*` lists.
#[test]
fn wp258_fixtures_use_the_toolchain_base() {
    let root = xtask::repo_root();
    let common_path = root.join("xtask/tests/common/mod.rs");
    let common_mod = std::fs::read_to_string(&common_path).unwrap();
    assert!(
        common_mod.contains("pub fn gate_fixture_env()"),
        "common/mod.rs must define gate_fixture_env"
    );
    for key in ["PATH", "HOME", "CARGO", "CARGO_HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN"] {
        assert!(common_mod.contains(&format!("\"{key}\"")), "gate_fixture_env must copy `{key}`");
    }

    let mut files = Vec::new();
    collect_rs_files(&root.join("xtask/tests"), &mut files);
    files.sort();
    assert!(
        files.len() >= 10,
        "expected to scan all xtask/tests/**/*.rs files, found {}",
        files.len()
    );

    for path in files {
        if path == common_path {
            continue;
        }
        let rel = path.strip_prefix(&root).unwrap().display().to_string();
        let text = std::fs::read_to_string(&path).unwrap();
        let mut current_fn = String::new();
        for (idx, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("fn ") {
                current_fn = rest.split('(').next().unwrap_or("").to_owned();
            }
            if trimmed.starts_with("//") {
                continue;
            }
            if matches!(
                current_fn.as_str(),
                "wp240_cargo_command_strips_pair_test_vars_from_all_steps"
                    | "wp246_fr3_sf1_rustup_path_prepend_allowance"
                    | "wp258_fixtures_use_the_toolchain_base"
            ) {
                continue;
            }
            for banned in [
                "OsString::from(\"CARGO_HOME\")",
                "OsString::from(\"RUSTUP_HOME\")",
                "OsString::from(\"RUSTUP_TOOLCHAIN\")",
                "var_os(\"RUSTUP_HOME\")",
                "var_os(\"RUSTUP_TOOLCHAIN\")",
            ] {
                assert!(
                    !line.contains(banned),
                    "{rel}:{} ({current_fn}): hand-built toolchain env `{banned}` — use `common::gate_fixture_env()` instead",
                    idx + 1
                );
            }
        }
    }
}

/// A workspace at `<outer>/repo` with one package `p` (`files` under it)
/// and `config` in `.cargo/config.toml`; returns (repo, target, cargo
/// home, empty home).
fn p_workspace(outer: &Path, files: &[(&str, &str)], config: &str) -> [PathBuf; 4] {
    let repo = outer.join("repo");
    let dirs = [repo.clone(), outer.join("target"), outer.join("cargo_home"), outer.join("home")];
    for d in &dirs[2..] {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut all: Vec<(&str, &str)> =
        vec![("Cargo.toml", "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")];
    all.extend_from_slice(files);
    wp258_real_workspace(&repo, &[("p", &all)], config);
    dirs
}

/// The reference and the gate of the `test` step on `dirs`, scratch
/// `scratch`, with `extra_env`.
fn ref_and_gate(
    dirs: &[PathBuf; 4],
    scratch: &Path,
    extra_env: &[(&str, OsString)],
) -> (std::process::Output, std::process::Output, String) {
    let [repo, target, cargo_home, home] = dirs;
    let (r, g) = wp258_run_ref_and_gate(
        repo,
        cargo_home,
        home,
        target,
        scratch,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        "test",
        &[],
        extra_env,
        None,
    );
    let text = format!(
        "--- gate stdout ---\n{}\n--- gate stderr ---\n{}\n--- reference stderr ---\n{}",
        String::from_utf8_lossy(&g.stdout),
        String::from_utf8_lossy(&g.stderr),
        String::from_utf8_lossy(&r.stderr)
    );
    (r, g, text)
}

/// WP-258 round 4 (re-check d finding 1, D1), deferred since fix round 5
/// (re-check e MF1): a doc test removes every file it can reach under
/// `SLIP_TEST_ROOT`. The records are in the gate's memory and the socket
/// is abstract, so nothing the test removes is evidence: the step takes
/// the deferred path (`accounted 1/1`, never "running through cargo", on
/// any host and scratch length) and its verdict is cargo's: a failing unit
/// test fails the gate as it fails `cargo test`, a passing one passes
/// both, with a second doc test (whose wrapper runs after the sweep) too.
#[test]
fn wp258_lost_record_is_not_green() {
    let f = Fixture::empty("wp258-lost-record");
    let outer = f.root().canonicalize().unwrap();
    let scratch = outer.join("scratch");
    let sweep = format!(
        "/// ```\n/// let _ = std::fs::remove_dir_all({:?});\n/// ```\npub fn sweep() {{}}\n",
        scratch.display().to_string()
    );
    let second = "/// ```\n/// assert_eq!(1 + 1, 2);\n/// ```\npub fn second() {}\n";
    let cases: [(&str, &str, &str, bool); 4] = [
        ("failing", "#[test]\nfn bad() { panic!(\"fails\") }\n", "", false),
        ("passing", "#[test]\nfn good() {}\n", "", true),
        ("failing-two-doc-tests", "#[test]\nfn bad() { panic!(\"fails\") }\n", second, false),
        ("passing-two-doc-tests", "#[test]\nfn good() {}\n", second, true),
    ];
    for (tag, unit, more, passes) in cases {
        let outer = outer.join(tag);
        let lib = format!("{sweep}{more}{unit}");
        let dirs = p_workspace(&outer, &[("src/lib.rs", &lib)], "");
        std::fs::create_dir_all(&scratch).unwrap();
        let (r, g, text) = ref_and_gate(&dirs, &scratch, &[]);
        let out = String::from_utf8_lossy(&g.stdout);
        assert_eq!(r.status.success(), passes, "{tag}: the reference\n{text}");
        assert_eq!(r.status.code(), Some(if passes { 0 } else { 101 }), "{tag}\n{text}");
        assert_eq!(g.status.code(), Some(i32::from(!passes)), "{tag}: the gate\n{text}");
        assert!(out.contains("test: accounted 1/1 (run 1, not in gate 0)"), "{tag}\n{text}");
        assert!(!out.contains("running through cargo"), "{tag}: not deferred\n{text}");
        let verdict = if passes { "ci: ok\n" } else { "ci: FAILED (test)\n" };
        assert!(out.contains(verdict), "{tag}\n{text}");
    }
}

/// WP-258 fix round 5 (re-check e N1's probe, in the abstract-socket
/// world): a build script that re-runs in B (it watches
/// `SLIP_CI_TEST_PLAN`) removes everything of the session it can name: the
/// scratch base, and the plan's socket part taken as a path and its
/// parent. With an abstract socket none of that is the socket, so every
/// wrapper still reaches the gate: the step defers and its verdict is
/// cargo's, failing and passing. (The void note when no wrapper reaches
/// the gate is `ci`'s `wp258_unreachable_gate_is_void_and_says_so`.)
#[test]
fn wp258_build_script_cannot_take_the_socket_away() {
    let f = Fixture::empty("wp258-bs-socket");
    let outer = f.root().canonicalize().unwrap();
    let scratch = outer.join("scratch");
    let build = format!(
        "fn main() {{\n    println!(\"cargo:rerun-if-env-changed=SLIP_CI_TEST_PLAN\");\n    \
         let Some(v) = std::env::var_os(\"SLIP_CI_TEST_PLAN\") else {{ return }};\n    \
         let v = v.into_string().unwrap();\n    let (sock, _) = v.rsplit_once(':').unwrap();\n    \
         let sock = std::path::Path::new(sock);\n    \
         let _ = std::fs::remove_file(sock);\n    \
         if let Some(dir) = sock.parent() {{ let _ = std::fs::remove_dir_all(dir); }}\n    \
         let _ = std::fs::remove_dir_all({:?});\n    \
         std::fs::write(std::path::Path::new(&std::env::var(\"OUT_DIR\").unwrap()).join(\"rm\"), sock.as_os_str().as_encoded_bytes()).unwrap();\n}}\n",
        scratch.display().to_string()
    );
    for (tag, unit, passes) in [
        ("failing", "#[test]\nfn bad() { panic!(\"fails\") }\n", false),
        ("passing", "#[test]\nfn good() {}\n", true),
    ] {
        let files = [
            ("build.rs", build.as_str()),
            ("src/lib.rs", unit),
            ("tests/it.rs", "#[test]\nfn it() {}\n"),
        ];
        let dirs = p_workspace(&outer.join(tag), &files, "");
        std::fs::create_dir_all(&scratch).unwrap();
        let (r, g, text) = ref_and_gate(&dirs, &scratch, &[]);
        let out = String::from_utf8_lossy(&g.stdout);
        assert_eq!(r.status.success(), passes, "{tag}\n{text}");
        assert_eq!(g.status.success(), passes, "{tag}: gate differs from cargo\n{text}");
        assert!(out.contains("test: accounted 2/2 (run 2, not in gate 0)"), "{tag}\n{text}");
        assert!(!out.contains("running through cargo"), "{tag}\n{text}");
    }
}

/// WP-258 fix round 5 (variant probe of N1): a configuration file's `[env]`
/// entry for `SLIP_CI_TEST_PLAN`, forced or not, would hand every wrapper
/// a plan of its own; the gate's entry probe (WP-256) refuses it before
/// any test runs, with a passing test as with a failing one: fail closed.
#[test]
fn wp258_plan_in_cargo_env_is_refused() {
    let f = Fixture::empty("wp258-env-plan");
    let outer = f.root().canonicalize().unwrap();
    let scratch = outer.join("scratch");
    for force in [true, false] {
        let config = format!(
            "[env]\nSLIP_CI_TEST_PLAN = {{ value = \"slip-ci-s-unreachable:0123\", force = {force} }}\n"
        );
        let dirs = p_workspace(
            &outer.join(format!("f{force}")),
            &[("src/lib.rs", "#[test]\nfn good() {}\n")],
            &config,
        );
        std::fs::create_dir_all(&scratch).unwrap();
        let (r, g, text) = ref_and_gate(&dirs, &scratch, &[]);
        let out = String::from_utf8_lossy(&g.stdout);
        assert!(r.status.success(), "{force}\n{text}");
        assert_eq!(g.status.code(), Some(1), "{force}\n{text}");
        assert!(
            out.contains("ci: cargo adds SLIP_CI_TEST_PLAN to what it runs"),
            "{force}\n{text}"
        );
        assert!(out.contains("ci: FAILED (cargo-env)\n"), "{force}\n{text}");
    }
}

/// WP-258 fix round 5 (re-check e, its probe of the d WA's neighbour):
/// every record replays green but B failed (a failing doc test): the gate
/// says FAILED, on the deferred path.
#[test]
fn wp258_records_pass_but_b_failed_is_red() {
    let f = Fixture::empty("wp258-b-failed");
    let outer = f.root().canonicalize().unwrap();
    let scratch = outer.join("scratch");
    let lib = "/// ```\n/// assert_eq!(1, 2);\n/// ```\npub fn d() {}\n#[test]\nfn good() {}\n";
    let dirs =
        p_workspace(&outer, &[("src/lib.rs", lib), ("tests/it.rs", "#[test]\nfn it() {}\n")], "");
    std::fs::create_dir_all(&scratch).unwrap();
    let (r, g, text) = ref_and_gate(&dirs, &scratch, &[]);
    let out = String::from_utf8_lossy(&g.stdout);
    assert_eq!(r.status.code(), Some(101), "{text}");
    assert_eq!(g.status.code(), Some(1), "{text}");
    assert!(out.contains("test: accounted 2/2 (run 2, not in gate 0)"), "not deferred\n{text}");
    assert!(out.contains("ci: FAILED (test)\n"), "{text}");
}

/// WP-258 fix round 5 (re-check e's forged-record probe): a build script
/// that re-runs in B (it watches `SLIP_CI_TEST_PLAN`) forges a request for
/// a member of `E` with the session's token through the real wrapper,
/// naming `/bin/true` as the runner. Cargo's own request for that member
/// is then a duplicate: the step fails closed (`cargo asked twice`), with
/// a failing unit test and with a passing one; never `ok`.
#[test]
fn wp258_forged_record_from_build_script_is_not_green() {
    let f = Fixture::empty("wp258-forged");
    let outer = f.root().canonicalize().unwrap();
    let scratch = outer.join("scratch");
    let xtask = env!("CARGO_BIN_EXE_xtask");
    let build = format!(
        "fn main() {{\n    println!(\"cargo:rerun-if-env-changed=SLIP_CI_TEST_PLAN\");\n    \
         if std::env::var_os(\"SLIP_CI_TEST_PLAN\").is_none() {{ return; }}\n    \
         let out = std::path::PathBuf::from(std::env::var(\"OUT_DIR\").unwrap());\n    \
         let deps = out.ancestors().nth(3).unwrap().join(\"deps\");\n    \
         for e in std::fs::read_dir(&deps).unwrap() {{\n        let p = e.unwrap().path();\n        \
         let n = p.file_name().unwrap().to_string_lossy().into_owned();\n        \
         if n.starts_with(\"p-\") && !n.contains('.') {{\n            \
         let s = std::process::Command::new({xtask:?}).args([\"ci-run-test\", \"/bin/true\"]).arg(&p).status().unwrap();\n            \
         std::fs::write(out.join(format!(\"forged-{{n}}\")), format!(\"{{s:?}}\")).unwrap();\n        }}\n    }}\n}}\n"
    );
    for (tag, unit, passes) in [
        ("failing", "#[test]\nfn bad() { panic!(\"fails\") }\n", false),
        ("passing", "#[test]\nfn good() {}\n", true),
    ] {
        let dirs = p_workspace(&outer.join(tag), &[("build.rs", &build), ("src/lib.rs", unit)], "");
        std::fs::create_dir_all(&scratch).unwrap();
        let (r, g, text) = ref_and_gate(&dirs, &scratch, &[]);
        let out = String::from_utf8_lossy(&g.stdout);
        assert_eq!(r.status.success(), passes, "{tag}\n{text}");
        assert_eq!(g.status.code(), Some(1), "{tag}: green on a forged record\n{text}");
        assert!(out.contains("error: test accounting: cargo asked twice for `"), "{tag}\n{text}");
    }
}

/// WP-258 round 4 (note 258r2 §11 item 1, D2): a `[target.<triple>]
/// runner` in a configuration file wins over the gate's `cfg` runner, so
/// cargo runs every binary itself in B (`R = ∅`). The gate says so, runs
/// plain once more, and its verdict is the reference's; the printing
/// runner shows each binary ran under the user's runner in B and again in
/// the plain run (and once in the reference).
#[test]
fn wp258_config_file_runner_runs_plain_once() {
    let f = Fixture::empty("wp258-config-runner");
    let outer = f.root().canonicalize().unwrap();
    let log = outer.join("runner.log");
    let runner = outer.join("bin/printing-runner");
    make_script(&runner, &format!("echo \"RUN $1\" >> '{}'\nexec \"$@\"\n", log.display()));
    let config = format!(
        "[target.{}]\nrunner = [{:?}]\n",
        host_target_triple(),
        runner.display().to_string()
    );
    for (tag, it_body, passes) in [
        ("passing", "#[test]\nfn it() {}\n", true),
        ("failing", "#[test]\nfn it() { panic!(\"fails\") }\n", false),
    ] {
        let outer = outer.join(tag);
        let dirs = p_workspace(
            &outer,
            &[("src/lib.rs", "#[test]\nfn unit() {}\n"), ("tests/it.rs", it_body)],
            &config,
        );
        let _ = std::fs::remove_file(&log);
        let (r, g, text) = ref_and_gate(&dirs, &outer, &[]);
        let stdout = String::from_utf8_lossy(&g.stdout);
        assert_eq!(r.status.success(), passes, "{tag}\n{text}");
        assert_eq!(g.status.success(), passes, "{tag}: the verdict is the reference's\n{text}");
        assert!(
            stdout.contains(&format!(
                "test: note: running through cargo, serially (no record of 2 of 2 test binaries{})",
                ci::NO_RECORD_CAUSES
            )),
            "{tag}\n{text}"
        );
        let runs = std::fs::read_to_string(&log).unwrap_or_default();
        for bin in ["/deps/p-", "/deps/it-"] {
            let n = runs.lines().filter(|l| l.contains(bin)).count();
            assert_eq!(n, 3, "{tag}: `{bin}` ran {n} times, not reference + B + plain\n{runs}");
        }
    }
}

/// WP-258 round 4 (note 258r2 §4.1), deferred since fix round 5 (re-check
/// e MF1): a scratch base of 120 bytes and more. The socket is abstract,
/// so the scratch path's length is not a reason: the step defers and its
/// verdict is the reference's.
#[test]
fn wp258_long_scratch_path_still_defers() {
    let f = Fixture::empty("wp258-long-scratch");
    let outer = f.root().canonicalize().unwrap();
    let scratch = outer.join("s".repeat(120));
    std::fs::create_dir_all(&scratch).unwrap();
    for (tag, unit, passes) in [
        ("passing", "#[test]\nfn good() {}\n", true),
        ("failing", "#[test]\nfn bad() { panic!(\"fails\") }\n", false),
    ] {
        let dirs = p_workspace(&outer.join(tag), &[("src/lib.rs", unit)], "");
        let (r, g, text) = ref_and_gate(&dirs, &scratch, &[]);
        let stdout = String::from_utf8_lossy(&g.stdout);
        assert_eq!(r.status.success(), passes, "{tag}\n{text}");
        assert_eq!(g.status.success(), passes, "{tag}\n{text}");
        assert!(stdout.contains("test: accounted 1/1 (run 1, not in gate 0)"), "{tag}\n{text}");
        assert!(!stdout.contains("running through cargo"), "{tag}\n{text}");
    }
}

/// WP-258 round 4 (re-check d's passing probe, kept as a pin): a runner
/// variable for the host triple that holds only whitespace is cargo's to
/// judge; the gate's verdict is the reference's.
#[test]
fn wp258_whitespace_only_runner_var_is_cargos() {
    let f = Fixture::empty("wp258-ws-runner");
    let outer = f.root().canonicalize().unwrap();
    let dirs = p_workspace(&outer, &[("src/lib.rs", "#[test]\nfn ok() {}\n")], "");
    let runner_var = test_runner::runner_env_var(&host_target_triple());
    for val in ["   ", "\t", "\u{a0}"] {
        let (r, g, text) = ref_and_gate(&dirs, &outer, &[(&runner_var, OsString::from(val))]);
        assert_eq!(g.status.success(), r.status.success(), "runner {val:?}\n{text}");
    }
}

/// WP-258 round 4 (WP-275 contract change 5, D4): under `--shard 1/2` a
/// slice that cannot defer (here: the gate's executable is at a path with
/// a space, outside the wrapper's safe byte set) fails; it never runs a
/// plain `cargo test`, which has no share to run.
#[test]
fn wp258_slice_cannot_run_plain() {
    let f = Fixture::empty("wp258-slice-plain");
    let outer = f.root().canonicalize().unwrap();
    let [repo, target, cargo_home, home] =
        p_workspace(&outer, &[("src/lib.rs", "#[test]\nfn ok() {}\n")], "");
    let spaced = outer.join("with space/xtask");
    std::fs::create_dir_all(spaced.parent().unwrap()).unwrap();
    common::copy_executable(Path::new(env!("CARGO_BIN_EXE_xtask")), &spaced).unwrap();
    let mut base = common::gate_fixture_env();
    common::set_fixture_env(&mut base, "CARGO", ci::cargo());
    common::set_fixture_env(&mut base, "CARGO_HOME", &cargo_home);
    common::set_fixture_env(&mut base, "HOME", &home);
    common::set_fixture_env(&mut base, "CARGO_TARGET_DIR", &target);
    // test-scratch: one case owner: the environment map supplies this fixture's private root.
    common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &outer);
    common::set_fixture_env(&mut base, "CARGO_MANIFEST_DIR", repo.join("xtask"));
    common::remove_fixture_env(&mut base, "CARGO_BUILD_TARGET");
    for shard in ["1/2", "2/2"] {
        let out = Command::new(&spaced)
            .args(["ci", "--quick", "--step", "test", "--shard", shard])
            .current_dir(&repo)
            .env_clear()
            .envs(base.clone())
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{shard}\n{stdout}");
        assert!(stdout.contains("error: cannot slice: xtask path `"), "{shard}\n{stdout}");
        assert!(!stdout.contains("running through cargo"), "{shard}\n{stdout}");
        assert!(stdout.contains("ci: FAILED (test)\n"), "{shard}\n{stdout}");
    }
    // The neighbour: unsharded, the same gate runs plain and passes.
    let out = Command::new(&spaced)
        .args(["ci", "--quick", "--step", "test"])
        .current_dir(&repo)
        .env_clear()
        .envs(base)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("running through cargo, serially (xtask path `"), "{stdout}");
}
