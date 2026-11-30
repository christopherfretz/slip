//! `cargo xtask ci` (spec/harness.md §2), with a fake `cargo`: a shell
//! script that logs its arguments, fails when they contain the word in
//! `FAKE_CARGO_FAIL`, and serves fixture `metadata` and `test --no-run` JSON
//! streams pointing at real stub test executables. Neither the real `kiln`
//! step nor the full gate runs here.

#![cfg(unix)]

mod common;

use common::Fixture;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use xtask::ci::{self, KILN_CRATES, Options};
use xtask::test_runner::{self, ShardConfig, ShardSpec};

const FAKE: &str = "#!/bin/sh\n\
    [ \"$1\" = --probe ] && exit 0\n\
    echo \"$*\" >> \"$FAKE_CARGO_LOG\"\n\
    case \" $* \" in *\" $FAKE_CARGO_FAIL \"*) exit 1 ;; esac\n\
    if [ \"$1\" = metadata ]; then\n\
      if [ -n \"$FAKE_CARGO_META\" ] && [ -f \"$FAKE_CARGO_META\" ]; then\n\
        cat \"$FAKE_CARGO_META\"\n\
        exit 0\n\
      fi\n\
      exit 1\n\
    fi\n\
    if [ \"$1\" = test ] && [ \"$2\" = --no-run ]; then\n\
      case \" $* \" in\n\
        *\" -p slip_kiln \"*)\n\
          [ -n \"$FAKE_CARGO_KILN_JSON\" ] && [ -f \"$FAKE_CARGO_KILN_JSON\" ] && cat \"$FAKE_CARGO_KILN_JSON\"\n\
          ;;\n\
        *)\n\
          [ -n \"$FAKE_CARGO_TEST_JSON\" ] && [ -f \"$FAKE_CARGO_TEST_JSON\" ] && cat \"$FAKE_CARGO_TEST_JSON\"\n\
          ;;\n\
      esac\n\
      exit 0\n\
    fi\n\
    exit 0\n";

fn write_script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    let full = format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}");
    f.write(rel, &full);
    let path = f.path(rel);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&path);
    path
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

struct FakeEnv {
    f: Fixture,
    cargo: PathBuf,
    log: PathBuf,
    meta: PathBuf,
    test_json: PathBuf,
    kiln_json: PathBuf,
    target_dir: PathBuf,
    markers: PathBuf,
    cargo_home: PathBuf,
}

impl FakeEnv {
    /// Creates a fake cargo fixture with `test_targets` under the default
    /// member `fake_default` and 1 target `kiln_check` under `slip_kiln`.
    fn new(tag: &str, test_targets: &[(&str, &str)]) -> Self {
        let f = Fixture::new(tag);
        f.write("bin/cargo", FAKE);
        let cargo = f.path("bin/cargo");
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
        common::wait_executable(&cargo);
        let log = f.path("log");
        let target_dir = f.path("target");
        let markers = f.path("markers");
        let cargo_home = f.path("cargo_home");
        std::fs::create_dir_all(&target_dir).unwrap();
        std::fs::create_dir_all(&markers).unwrap();
        std::fs::create_dir_all(&cargo_home).unwrap();
        std::fs::create_dir_all(f.path("crates/fake_default")).unwrap();
        for crate_name in KILN_CRATES {
            std::fs::create_dir_all(f.path(&format!("crates/{crate_name}"))).unwrap();
        }

        let def_id = "path+file:///fake/crates/fake_default#0.0.0";
        let def_manifest = f.path("crates/fake_default/Cargo.toml");
        let mut def_targets_json = Vec::new();
        let mut test_lines = Vec::new();
        for (tname, extra_body) in test_targets {
            let exe = write_script(
                &f,
                &format!("bins/{tname}"),
                &format!(": > \"{m}/{tname}\"\n{extra_body}\n", m = markers.display()),
            );
            let src = f.path(&format!("crates/fake_default/tests/{tname}.rs"));
            def_targets_json.push(format!(
                r#"{{"name":"{tname}","kind":["test"],"src_path":"{}","test":true}}"#,
                json_escape(&src.to_string_lossy())
            ));
            test_lines.push(format!(
                r#"{{"reason":"compiler-artifact","package_id":"{def_id}","manifest_path":"{}","target":{{"kind":["test"],"name":"{tname}","src_path":"{}"}},"profile":{{"test":true}},"executable":"{}"}}"#,
                json_escape(&def_manifest.to_string_lossy()),
                json_escape(&src.to_string_lossy()),
                json_escape(&exe.to_string_lossy()),
            ));
        }
        test_lines.push(r#"{"reason":"build-finished","success":true}"#.to_owned());

        let kiln_exe = write_script(
            &f,
            "bins/kiln_check",
            &format!(": > \"{m}/kiln_check\"\n", m = markers.display()),
        );
        let kiln_id = "path+file:///fake/crates/slip_kiln#0.0.0";
        let kiln_manifest = f.path("crates/slip_kiln/Cargo.toml");
        let kiln_src = f.path("crates/slip_kiln/tests/kiln_check.rs");
        let kiln_lines = [
            format!(
                r#"{{"reason":"build-script-executed","package_id":"{kiln_id}","env":[["SLIP_KILN_PIN","deadbeef"]],"out_dir":"{}"}}"#,
                json_escape(&target_dir.join("out").to_string_lossy())
            ),
            format!(
                r#"{{"reason":"compiler-artifact","package_id":"{kiln_id}","manifest_path":"{}","target":{{"kind":["test"],"name":"kiln_check","src_path":"{}"}},"profile":{{"test":true}},"executable":"{}"}}"#,
                json_escape(&kiln_manifest.to_string_lossy()),
                json_escape(&kiln_src.to_string_lossy()),
                json_escape(&kiln_exe.to_string_lossy()),
            ),
            r#"{"reason":"build-finished","success":true}"#.to_owned(),
        ];

        let mut packages_json = vec![format!(
            r#"{{"id":"{def_id}","name":"fake_default","version":"0.0.0","manifest_path":"{}","authors":[],"targets":[{}]}}"#,
            json_escape(&def_manifest.to_string_lossy()),
            def_targets_json.join(",")
        )];
        for &crate_name in KILN_CRATES {
            let cid = format!("path+file:///fake/crates/{crate_name}#0.0.0");
            let cmanifest = f.path(&format!("crates/{crate_name}/Cargo.toml"));
            let targets = if crate_name == "slip_kiln" {
                format!(
                    r#"{{"name":"kiln_check","kind":["test"],"src_path":"{}","test":true}}"#,
                    json_escape(&kiln_src.to_string_lossy())
                )
            } else {
                String::new()
            };
            packages_json.push(format!(
                r#"{{"id":"{cid}","name":"{crate_name}","version":"0.0.0","manifest_path":"{}","authors":[],"targets":[{targets}]}}"#,
                json_escape(&cmanifest.to_string_lossy())
            ));
        }

        let meta_text = format!(
            r#"{{"target_directory":"{}","workspace_default_members":["{def_id}"],"packages":[{}]}}"#,
            json_escape(&target_dir.to_string_lossy()),
            packages_json.join(",")
        );
        f.write("meta.json", &meta_text);
        f.write("test.jsonl", &(test_lines.join("\n") + "\n"));
        f.write("kiln.jsonl", &(kiln_lines.join("\n") + "\n"));

        let meta = f.path("meta.json");
        let test_json = f.path("test.jsonl");
        let kiln_json = f.path("kiln.jsonl");
        Self { f, cargo, log, meta, test_json, kiln_json, target_dir, markers, cargo_home }
    }

    fn step_env(&self) -> ci::StepEnv {
        let mut env = ci::StepEnv::isolated(std::env::var_os("PATH"));
        if let Some(rustc) = std::env::var_os("RUSTC") {
            env.runner_env.push((OsString::from("RUSTC"), rustc));
        }
        env.test_root = Some(self.f.root().to_path_buf());
        env.cargo_target_dir = Some(self.target_dir.clone());
        env.cargo_home = Some(self.cargo_home.clone());
        env
    }

    fn xtask_cmd(&self, a: &[&str], fail: &str) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
        cmd.arg("ci")
            .args(a)
            .env("CARGO", &self.cargo)
            .env("CARGO_HOME", &self.cargo_home)
            .env("CARGO_TARGET_DIR", &self.target_dir)
            .env("SLIP_TEST_ROOT", self.f.root())
            .env("FAKE_CARGO_LOG", &self.log)
            .env("FAKE_CARGO_FAIL", fail)
            .env("FAKE_CARGO_META", &self.meta)
            .env("FAKE_CARGO_TEST_JSON", &self.test_json)
            .env("FAKE_CARGO_KILN_JSON", &self.kiln_json)
            .env_remove("SLIP_BLESS")
            .env_remove("SLIP_CI_JOBS")
            .env_remove("SLIP_CI_EST_RSS_KB")
            .env_remove("SLIP_TEST_RSS_CAP_KB")
            .env_remove("CARGO_BUILD_TARGET")
            .env_remove("MAKEFLAGS");
        // Strip any host runner vars so tests control runner resolution explicitly.
        for (k, _) in std::env::vars_os() {
            if let Some(ks) = k.to_str()
                && ks.starts_with("CARGO_TARGET_")
                && ks.ends_with("_RUNNER")
            {
                cmd.env_remove(&k);
            }
        }
        cmd
    }

    fn wrapped(&self, fail: &str) -> PathBuf {
        write_script(
            &self.f,
            "bin/wrap",
            &format!(
                "FAKE_CARGO_LOG='{}' FAKE_CARGO_FAIL='{fail}' \
                 FAKE_CARGO_META='{}' FAKE_CARGO_TEST_JSON='{}' FAKE_CARGO_KILN_JSON='{}' \
                 exec '{}' \"$@\"\n",
                self.log.display(),
                self.meta.display(),
                self.test_json.display(),
                self.kiln_json.display(),
                self.cargo.display(),
            ),
        )
    }
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| (*s).to_owned()).collect()
}

/// Runs the xtask binary's `ci` with a 1-binary fake cargo; (exit code, stdout, log).
fn run_binary(a: &[&str], fail: &str, tag: &str) -> (Option<i32>, String, String) {
    let env = FakeEnv::new(tag, &[("alpha", "echo alpha-ok")]);
    let out = env.xtask_cmd(a, fail).output().unwrap();
    let log = std::fs::read_to_string(&env.log).unwrap_or_default();
    (out.status.code(), String::from_utf8(out.stdout).unwrap(), log)
}

/// Extracts the gate's summary/step lines (`==> …`, `<step>: ok …`, `<step>: FAILED`,
/// `transform: no transform …`, `ci: …`) with durations replaced by `T` after
/// checking every duration has one decimal.
fn normalise_gate_lines(out: &str) -> Vec<String> {
    out.lines()
        .filter(|l| {
            l.starts_with("==> ")
                || l.starts_with("ci: ")
                || l.contains(": ok (")
                || l.ends_with(": FAILED")
                || l.starts_with("transform: no transform tests yet")
        })
        .map(|l| match l.split_once(": ok (") {
            Some((name, rest)) => {
                let inner = rest.strip_suffix(')').unwrap_or_else(|| panic!("{l}"));
                let (secs_part, tail) = match inner.split_once("; ") {
                    Some((s, t)) => (s, Some(t)),
                    None => (inner, None),
                };
                check_one_decimal(secs_part, l);
                match tail {
                    None => format!("{name}: ok (Ts)"),
                    Some(t) => {
                        if let Some((prefix, longest_secs)) = t.rsplit_once(' ')
                            && prefix.contains(", longest ")
                        {
                            check_one_decimal(longest_secs, l);
                            format!("{name}: ok (Ts; {prefix} Ts)")
                        } else {
                            format!("{name}: ok (Ts; {t})")
                        }
                    }
                }
            }
            None => l.to_owned(),
        })
        .collect()
}

fn check_one_decimal(secs: &str, line: &str) {
    let secs = secs.strip_suffix('s').unwrap_or_else(|| panic!("{line}"));
    let (whole, frac) = secs.split_once('.').unwrap_or_else(|| panic!("{line}"));
    assert!(whole.parse::<u64>().is_ok() && frac.len() == 1, "{line}");
}

// §2: step selection.
#[test]
fn s2_parse_selects_steps_in_gate_order() {
    let steps = |a: &[&str]| ci::parse_args(&args(a)).map(|o| o.steps);
    let all = vec!["lint", "fmt", "clippy", "test", "kiln", "transform", "clang-lint", "release"];
    assert_eq!(steps(&[]), Ok(all));
    assert_eq!(steps(&["--quick"]), Ok(vec!["lint", "fmt", "clippy", "test"]));
    assert_eq!(
        steps(&["--step", "test", "--step", "lint", "--step", "test"]),
        Ok(vec!["lint", "test"])
    );
    assert_eq!(steps(&["--step", "kiln"]), Ok(vec!["kiln"]));
    assert_eq!(steps(&["--step", "clang-lint"]), Ok(vec!["clang-lint"]));
    assert_eq!(steps(&["--step", "release"]), Ok(vec!["release"]));
    assert_eq!(steps(&["--quick", "--step", "fmt"]), Ok(vec!["fmt"]));
    assert_eq!(ci::parse_args(&args(&["--keep-going"])).map(|o| o.keep_going), Ok(true));
}

// §2: usage errors exit 2 and run nothing.
#[test]
fn s2_usage_errors() {
    for a in [
        &["--step"][..],
        &["--step", "nosuch"],
        &["--quick", "--step", "kiln"],
        &["--quick", "--step", "clang-lint"],
        &["--quick", "--step", "release"],
        &["--fast"],
    ] {
        assert!(ci::parse_args(&args(a)).is_err(), "{a:?}");
        let (code, out, log) = run_binary(a, "", "usage");
        assert_eq!((code, out.as_str(), log.as_str()), (Some(2), "", ""), "{a:?}");
    }
}

// §2: the commands each step runs, through `$CARGO`, and the output lines.
#[test]
fn s2_binary_runs_cargo_steps() {
    let (code, out, log) =
        run_binary(&["--step", "test", "--step", "clippy", "--step", "fmt"], "", "bin");
    assert_eq!(code, Some(0), "{out}");
    assert_eq!(
        normalise_gate_lines(&out),
        [
            "==> fmt",
            "fmt: ok (Ts)",
            "==> clippy",
            "clippy: ok (Ts)",
            "==> test",
            "test: ok (Ts; 1 binary, longest alpha Ts)",
            "ci: ok"
        ]
    );
    assert!(out.contains("test: running 1 binary (N="), "{out}");
    assert_eq!(
        log,
        "fmt --all --check\n\
         clippy --all-targets -- -D warnings\n\
         test --no-run --message-format=json-render-diagnostics\n\
         metadata --no-deps --format-version 1\n\
         test --doc\n"
    );
}

// WP-206 (Mutation 4 kill): doc tests are invoked and a failing `test --doc`
// fails the step even when all test binaries pass.
#[test]
fn wp206_doc_tests_are_run_and_failure_fails_step() {
    let (code, out, log) = run_binary(&["--step", "test"], "--doc", "doctest-fail");
    assert_eq!(code, Some(1), "{out}");
    assert_eq!(
        log,
        "test --no-run --message-format=json-render-diagnostics\n\
         metadata --no-deps --format-version 1\n\
         test --doc\n"
    );
    assert!(out.contains("error: doc tests failed"), "{out}");
    assert!(out.contains("test: FAILED"), "{out}");
    assert!(out.contains("ci: FAILED (test)"), "{out}");
}

// §2: a failing step stops the gate and the exit status is 1.
#[test]
fn s2_failure_stops_the_gate() {
    let (code, out, log) =
        run_binary(&["--step", "fmt", "--step", "clippy", "--step", "test"], "clippy", "stop");
    assert_eq!(code, Some(1));
    assert_eq!(
        normalise_gate_lines(&out),
        ["==> fmt", "fmt: ok (Ts)", "==> clippy", "clippy: FAILED", "ci: FAILED (clippy)"]
    );
    assert_eq!(log, "fmt --all --check\nclippy --all-targets -- -D warnings\n");
}

// §2: `--keep-going` runs every step and names every failure.
#[test]
fn s2_keep_going() {
    let (code, out, _) = run_binary(
        &["--keep-going", "--step", "fmt", "--step", "test", "--step", "transform"],
        "--check",
        "keep",
    );
    assert_eq!(code, Some(1), "{out}");
    assert_eq!(
        normalise_gate_lines(&out),
        [
            "==> fmt",
            "fmt: FAILED",
            "==> test",
            "test: ok (Ts; 1 binary, longest alpha Ts)",
            "==> transform",
            "transform: ok (Ts)",
            "ci: FAILED (fmt)",
        ]
    );
}

// §2: the full gate, over a fixture so the `lint` step is deterministic:
// the order of all eight steps and the `kiln` step's commands.
#[test]
fn s2_full_gate_order() {
    let env = FakeEnv::new("full", &[("alpha", "echo alpha-ok")]);
    let wrap = env.wrapped("");
    let opts = ci::parse_args(&[]).unwrap();
    let step_env = env.step_env();
    let mut out = Vec::new();
    let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &step_env, &mut out);
    let out = String::from_utf8(out).unwrap();
    assert!(ok, "{out}");
    assert_eq!(
        normalise_gate_lines(&out),
        [
            "==> lint",
            "lint: ok (Ts)",
            "==> fmt",
            "fmt: ok (Ts)",
            "==> clippy",
            "clippy: ok (Ts)",
            "==> test",
            "test: ok (Ts; 1 binary, longest alpha Ts)",
            "==> kiln",
            "kiln: ok (Ts; 1 binary, longest kiln_check Ts)",
            "==> transform",
            "transform: no transform tests yet (spec/harness.md §6)",
            "transform: ok (Ts)",
            "==> clang-lint",
            "clang-lint: ok (Ts)",
            "==> release",
            "release: ok (Ts)",
            "ci: ok",
        ]
    );
    let k = "-p slip_kiln -p slip_digest -p slip_script -p slip_refactor -p slip_cli";
    assert_eq!(
        std::fs::read_to_string(&env.log).unwrap(),
        format!(
            "fmt --all --check\n\
             clippy --all-targets -- -D warnings\n\
             test --no-run --message-format=json-render-diagnostics\n\
             metadata --no-deps --format-version 1\n\
             test --doc\n\
             clippy {k} --all-targets -- -D warnings\n\
             test --no-run --message-format=json-render-diagnostics {k}\n\
             metadata --no-deps --format-version 1\n\
             test --doc {k}\n\
             xtask transform --clang-lint\n\
             check --workspace --release --all-targets\n"
        )
    );
}

// §2 and §3: the `lint` step reports the violations and fails the gate.
#[test]
fn s2_lint_step_fails_on_violations() {
    let f = Fixture::new("lintstep");
    f.write("docs/x.md", "[a](missing.md)\n");
    let opts = Options { steps: vec!["lint"], keep_going: false, ..Options::default() };
    let step_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let mut out = Vec::new();
    assert!(!ci::run(&opts, f.root(), "/nonexistent/cargo".as_ref(), &step_env, &mut out));
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "==> lint\ndocs/x.md:1: doc-links: link `missing.md` points at no file\nlint: FAILED\n\
         ci: FAILED (lint)\n"
    );
}

// §2: a cargo that cannot be started fails its step.
#[test]
fn s2_missing_cargo_fails_the_step() {
    let f = Fixture::new("nocargo");
    let opts = Options { steps: vec!["fmt"], keep_going: false, ..Options::default() };
    let step_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let mut out = Vec::new();
    assert!(!ci::run(&opts, f.root(), "/nonexistent/cargo".as_ref(), &step_env, &mut out));
    let out = String::from_utf8(out).unwrap();
    assert!(
        out.starts_with("==> fmt\ncannot run `/nonexistent/cargo fmt --all --check`: "),
        "{out}"
    );
    assert!(out.ends_with("fmt: FAILED\nci: FAILED (fmt)\n"), "{out}");
}

// WP-090 (spec/landed/api/WP-090.md): `SLIP_BLESS` set, to any value, the
// empty one too, fails the gate before any step runs.
#[test]
fn wp090_the_gate_never_blesses() {
    assert_eq!(ci::bless_refusal(None), None);
    for value in ["1", "", "0"] {
        let env = FakeEnv::new("bless", &[("alpha", "echo ok")]);
        let out = env.xtask_cmd(&["--step", "test"], "").env("SLIP_BLESS", value).output().unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert_eq!(out.status.code(), Some(1), "SLIP_BLESS={value:?}: {stdout}");
        assert_eq!(
            stdout,
            format!(
                "{}\nci: FAILED (SLIP_BLESS is set)\n",
                ci::bless_refusal(Some(value.as_ref())).unwrap()
            )
        );
        assert!(stdout.starts_with(&format!("ci: SLIP_BLESS={value} is set;")), "{stdout}");
        assert_eq!(std::fs::read_to_string(&env.log).unwrap_or_default(), "", "no step ran");
    }
}

// §2 and spec/harness.md §6.3: with no transform test (no directory, or
// an area with none) the `transform` step prints today's line and runs
// nothing.
#[test]
fn s2_transform_step_without_tests() {
    let env = FakeEnv::new("transform-none", &[("alpha", "echo ok")]);
    let wrap = env.wrapped("");
    let opts = Options { steps: vec!["transform"], keep_going: false, ..Options::default() };
    let step_env = env.step_env();
    for _ in 0..2 {
        let mut out = Vec::new();
        assert!(ci::run(&opts, env.f.root(), wrap.as_os_str(), &step_env, &mut out));
        assert_eq!(
            normalise_gate_lines(&String::from_utf8(out).unwrap()),
            [
                "==> transform",
                "transform: no transform tests yet (spec/harness.md §6)",
                "transform: ok (Ts)",
                "ci: ok"
            ]
        );
        assert!(!env.log.exists());
        std::fs::create_dir_all(env.f.path("tests/transform/rename")).unwrap();
    }
}

// §2: with one transform test the step runs `cargo xtask transform`, and
// its failure fails the step.
#[test]
fn s2_transform_step_with_a_test() {
    let env = FakeEnv::new("transform-one", &[("alpha", "echo ok")]);
    env.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
    let opts = Options { steps: vec!["transform"], keep_going: false, ..Options::default() };
    let step_env = env.step_env();
    let wrap = env.wrapped("");
    let mut out = Vec::new();
    assert!(ci::run(&opts, env.f.root(), wrap.as_os_str(), &step_env, &mut out));
    assert_eq!(
        normalise_gate_lines(&String::from_utf8(out).unwrap()),
        ["==> transform", "transform: ok (Ts)", "ci: ok"]
    );
    assert_eq!(std::fs::read_to_string(&env.log).unwrap(), "xtask transform\n");
    let wrap = env.wrapped("transform");
    let mut out = Vec::new();
    assert!(!ci::run(&opts, env.f.root(), wrap.as_os_str(), &step_env, &mut out));
    assert_eq!(
        normalise_gate_lines(&String::from_utf8(out).unwrap()),
        ["==> transform", "transform: FAILED", "ci: FAILED (transform)"]
    );
}

// §2 (WP-177 FR1): the `clang-lint` step runs `cargo xtask transform --clang-lint`,
// and its failure fails the gate.
#[test]
fn s2_clang_lint_step() {
    let env = FakeEnv::new("clang-lint-step", &[("alpha", "echo ok")]);
    let opts = Options { steps: vec!["clang-lint"], keep_going: false, ..Options::default() };
    let step_env = env.step_env();
    let wrap = env.wrapped("");
    let mut out = Vec::new();
    assert!(ci::run(&opts, env.f.root(), wrap.as_os_str(), &step_env, &mut out));
    assert_eq!(
        normalise_gate_lines(&String::from_utf8(out).unwrap()),
        ["==> clang-lint", "clang-lint: ok (Ts)", "ci: ok"]
    );
    assert_eq!(std::fs::read_to_string(&env.log).unwrap(), "xtask transform --clang-lint\n");
    let wrap = env.wrapped("--clang-lint");
    let mut out = Vec::new();
    assert!(!ci::run(&opts, env.f.root(), wrap.as_os_str(), &step_env, &mut out));
    assert_eq!(
        normalise_gate_lines(&String::from_utf8(out).unwrap()),
        ["==> clang-lint", "clang-lint: FAILED", "ci: FAILED (clang-lint)"]
    );
}

// MF3: 0 binaries emitted by cargo test --no-run MUST fail both `test` and `kiln`.
#[test]
fn wp206_zero_binaries_fails_step() {
    for step in ["test", "kiln"] {
        let env = FakeEnv::new(&format!("zero-{step}"), &[("alpha", "echo ok")]);
        std::fs::write(&env.test_json, "").unwrap();
        std::fs::write(&env.kiln_json, "").unwrap();
        let out = env.xtask_cmd(&["--step", step], "").output().unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert_eq!(out.status.code(), Some(1), "{step} with 0 binaries must fail: {stdout}");
        assert!(stdout.contains("0 test binaries"), "{stdout}");
        assert!(stdout.contains(&format!("{step}: FAILED")), "{stdout}");
    }
}

// MF3: malformed JSON line, failing `cargo metadata`, and missing target vs
// metadata all fail closed on both `test` and `kiln`.
#[test]
fn wp206_malformed_json_metadata_and_mismatch_fail_closed() {
    // 1. Malformed JSON line.
    let env = FakeEnv::new("bad-json", &[("alpha", "echo ok")]);
    std::fs::write(&env.test_json, "{\"reason\":\"compiler-artifact\", broken\n").unwrap();
    let out = env.xtask_cmd(&["--step", "test"], "").output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("malformed JSON"), "{stdout}");

    // 2. Failing `cargo metadata`.
    let env2 = FakeEnv::new("bad-meta", &[("alpha", "echo ok")]);
    let out2 = env2.xtask_cmd(&["--step", "test"], "metadata").output().unwrap();
    let stdout2 = String::from_utf8(out2.stdout).unwrap();
    assert_eq!(out2.status.code(), Some(1), "{stdout2}");
    assert!(stdout2.contains("metadata"), "{stdout2}");

    // 3. Missing one binary vs `cargo metadata` (2 targets in metadata, only 1 in JSON).
    let env3 = FakeEnv::new("missing-target", &[("alpha", "echo a"), ("beta", "echo b")]);
    let lines: Vec<String> = std::fs::read_to_string(&env3.test_json)
        .unwrap()
        .lines()
        .filter(|l| !l.contains("\"name\":\"beta\""))
        .map(str::to_owned)
        .collect();
    std::fs::write(&env3.test_json, lines.join("\n") + "\n").unwrap();
    let out3 = env3.xtask_cmd(&["--step", "test"], "").output().unwrap();
    let stdout3 = String::from_utf8(out3.stdout).unwrap();
    assert_eq!(out3.status.code(), Some(1), "{stdout3}");
    assert!(stdout3.contains("missing 1 test target"), "{stdout3}");
}

// MF3 (kills M6 AND M10): when `slip-ci-times.json` contains only 1 of 2
// binaries, BOTH binaries MUST still execute and both must be counted.
#[test]
fn wp206_m6_and_m10_all_binaries_run_even_with_partial_times_file() {
    let env = FakeEnv::new("m6-m10", &[("alpha", "echo a"), ("beta", "echo b")]);
    let mut partial_times = BTreeMap::new();
    partial_times.insert("fake_default::test::alpha".to_owned(), 42.0);
    test_runner::save_times(&env.target_dir.join(test_runner::TIMES_FILE), &partial_times);

    let out = env.xtask_cmd(&["--step", "test"], "").output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(env.markers.join("alpha").exists(), "alpha did not run");
    assert!(env.markers.join("beta").exists(), "beta (unrecorded in times file) did not run!");
    assert!(stdout.contains("2 binaries"), "{stdout}");
}

// SF1 (kills M12): `CARGO_TARGET_<TRIPLE>_RUNNER` and `.cargo/config.toml`
// runner wrap test binaries, env overrides config, step header names the
// runner, and an unresolvable runner fails the step.
#[test]
fn wp206_m12_runner_env_and_config_wrap_binaries() {
    let host_triple = test_runner::target_triple(&|name| {
        matches!(name, "PATH" | "RUSTC").then(|| std::env::var_os(name)).flatten()
    })
    .expect("host rustc -vV triple");
    let runner_var = test_runner::runner_env_var(&host_triple);

    // 1. Env runner wraps binaries and appears in step header.
    let env = FakeEnv::new("m12-env", &[("alpha", "echo alpha-ok")]);
    let wrap_log = env.f.path("wrap.log");
    let wrapper = write_script(
        &env.f,
        "bin/env-runner",
        &format!("echo \"ENV_WRAP:$*\" >> \"{}\"\nexec \"$@\"\n", wrap_log.display()),
    );
    let out = env.xtask_cmd(&["--step", "test"], "").env(&runner_var, &wrapper).output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains(&format!("runner={}", wrapper.display())), "{stdout}");
    let logged = std::fs::read_to_string(&wrap_log).unwrap_or_default();
    assert!(
        logged.contains("ENV_WRAP:") && logged.contains("bins/alpha"),
        "runner did not wrap test binary: {logged}"
    );

    // 2. `.cargo/config.toml` runner wraps binaries when env var is absent,
    //    using an isolated `StepEnv` (MF-A: unaffected by ambient process env).
    let env2 = FakeEnv::new("m12-cfg", &[("alpha", "echo alpha-ok")]);
    let cfg_log = env2.f.path("cfg.log");
    let cfg_wrapper = write_script(
        &env2.f,
        "bin/cfg-runner",
        &format!("echo \"CFG_WRAP:$*\" >> \"{}\"\nexec \"$@\"\n", cfg_log.display()),
    );
    env2.f.write(
        ".cargo/config.toml",
        &format!(
            "[target.{host_triple}]\nrunner = [\"{}\"]\n",
            json_escape(&cfg_wrapper.to_string_lossy())
        ),
    );
    let wrap2 = env2.wrapped("");
    let opts = Options { steps: vec!["test"], keep_going: false, ..Options::default() };
    let step_env2 = env2.step_env();
    let mut buf = Vec::new();
    let ok = ci::run(&opts, env2.f.root(), wrap2.as_os_str(), &step_env2, &mut buf);
    let text = String::from_utf8(buf).unwrap();
    assert!(ok, "{text}");
    assert!(text.contains(&format!("runner={}", cfg_wrapper.display())), "{text}");
    let cfg_logged = std::fs::read_to_string(&cfg_log).unwrap_or_default();
    assert!(cfg_logged.contains("CFG_WRAP:"), "config runner did not run: {cfg_logged}");

    // 3. Unresolvable runner (missing executable) fails closed.
    let env3 = FakeEnv::new("m12-bad", &[("alpha", "echo alpha-ok")]);
    let out3 = env3
        .xtask_cmd(&["--step", "test"], "")
        .env(&runner_var, "/nonexistent/no-such-runner")
        .output()
        .unwrap();
    let stdout3 = String::from_utf8(out3.stdout).unwrap();
    assert_eq!(out3.status.code(), Some(1), "{stdout3}");
    assert!(stdout3.contains("not found or not executable"), "{stdout3}");
}

// SF2 (kills M13): `SLIP_DIGEST_ONLY`, `SLIP_TEST_THREADS`,
// `SLIP_DIGEST_DERIVED`, and `SLIP_DIGEST_TIMES` in the parent environment
// MUST NOT reach any child test binary in either `test` or `kiln` steps.
#[test]
fn wp206_m13_pair_test_vars_stripped_from_test_binaries() {
    let check_stripped = "\
        for v in SLIP_DIGEST_ONLY SLIP_TEST_THREADS SLIP_DIGEST_DERIVED SLIP_DIGEST_TIMES; do\n\
          eval \"val=\\${$v-}\"\n\
          if [ -n \"$val\" ]; then echo \"LEAKED $v=$val\" >&2; exit 42; fi\n\
        done\n";
    let env = FakeEnv::new("m13-strip", &[("check_env", check_stripped)]);
    // Also overwrite kiln_check binary so kiln step verifies stripping too.
    let _ = write_script(
        &env.f,
        "bins/kiln_check",
        &format!(": > \"{}/kiln_check\"\n{check_stripped}", env.markers.display()),
    );

    for step in ["test", "kiln"] {
        let out = env
            .xtask_cmd(&["--step", step], "")
            .env("SLIP_DIGEST_ONLY", "narrow_only")
            .env("SLIP_TEST_THREADS", "1")
            .env("SLIP_DIGEST_DERIVED", "1")
            .env("SLIP_DIGEST_TIMES", "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{step}: stripped env var leaked to child binary:\n{stdout}"
        );
    }
}

// SF5 end-to-end: build-script `env` (`SLIP_KILN_PIN`) reaches the child test
// binary while compile-time-only `CARGO_CRATE_NAME` and `CARGO_TARGET_TMPDIR`
// are not set.
#[test]
fn wp206_sf5_build_script_env_propagates_and_extra_cargo_vars_absent() {
    let env = FakeEnv::new("sf5-e2e", &[("alpha", "echo ok")]);
    let _ = write_script(
        &env.f,
        "bins/kiln_check",
        &format!(
            ": > \"{m}/kiln_check\"\n\
             [ \"$SLIP_KILN_PIN\" = deadbeef ] || {{ echo \"missing SLIP_KILN_PIN\" >&2; exit 11; }}\n\
             [ -z \"${{CARGO_CRATE_NAME-}}\" ] || {{ echo \"unexpected CARGO_CRATE_NAME\" >&2; exit 12; }}\n\
             [ -z \"${{CARGO_TARGET_TMPDIR-}}\" ] || {{ echo \"unexpected CARGO_TARGET_TMPDIR\" >&2; exit 13; }}\n",
            m = env.markers.display()
        ),
    );
    let out = env
        .xtask_cmd(&["--step", "kiln"], "")
        .env_remove("CARGO_CRATE_NAME")
        .env_remove("CARGO_TARGET_TMPDIR")
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(env.markers.join("kiln_check").exists());
}

// MF1 / SF-C / SF-D end-to-end: `SLIP_CI_JOBS` & `SLIP_CI_EST_RSS_KB` control
// concurrency, `SLIP_TEST_RSS_CAP_KB=0` and `SLIP_CI_EST_RSS_KB=0` mean no
// memory bound (accepted), and non-numeric values fail closed.
#[test]
fn wp206_mf1_ci_jobs_env_respected_and_invalid_fails() {
    let env = FakeEnv::new("mf1-ci", &[("alpha", "echo ok")]);
    let out = env.xtask_cmd(&["--step", "test"], "").env("SLIP_CI_JOBS", "2").output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("(N=2, ci_jobs=2,"), "{stdout}");

    // SF-C: `SLIP_TEST_RSS_CAP_KB=0` means no bound from the cap (must NOT fail).
    let out_cap0 =
        env.xtask_cmd(&["--step", "test"], "").env("SLIP_TEST_RSS_CAP_KB", "0").output().unwrap();
    let stdout_cap0 = String::from_utf8(out_cap0.stdout).unwrap();
    assert_eq!(out_cap0.status.code(), Some(0), "SLIP_TEST_RSS_CAP_KB=0 must pass: {stdout_cap0}");

    // SF-D: `SLIP_CI_EST_RSS_KB=0` disables the memory bound (`mem_cap=unbounded`).
    let out_est0 =
        env.xtask_cmd(&["--step", "test"], "").env("SLIP_CI_EST_RSS_KB", "0").output().unwrap();
    let stdout_est0 = String::from_utf8(out_est0.stdout).unwrap();
    assert_eq!(out_est0.status.code(), Some(0), "SLIP_CI_EST_RSS_KB=0 must pass: {stdout_est0}");
    assert!(stdout_est0.contains("mem_cap=unbounded"), "{stdout_est0}");

    for (var, val) in [
        ("SLIP_CI_JOBS", "0"),
        ("SLIP_CI_JOBS", "nope"),
        ("SLIP_TEST_RSS_CAP_KB", "nope"),
        ("SLIP_CI_EST_RSS_KB", "nope"),
    ] {
        let out_bad = env.xtask_cmd(&["--step", "test"], "").env(var, val).output().unwrap();
        let stdout_bad = String::from_utf8(out_bad.stdout).unwrap();
        assert_eq!(out_bad.status.code(), Some(1), "{var}={val} must fail: {stdout_bad}");
        assert!(stdout_bad.contains(var), "{stdout_bad}");
    }
}

// MF-A + SF-B + SF-D end-to-end: `StepEnv` controls all concurrency/cgroup
// inputs without touching ambient process state, and targets with disabled
// `required-features` are skipped with a clear note.
#[test]
fn wp206_mfa_step_env_and_sfb_required_features_note() {
    let env = FakeEnv::new("mfa-sfb", &[("alpha", "echo alpha-ok")]);
    // Inject a second `test: true` target requiring an unenabled feature into meta.json.
    let meta_raw = std::fs::read_to_string(&env.meta).unwrap();
    let extra_target = r#",{"name":"gpu_only","kind":["test"],"src_path":"/fake/tests/gpu_only.rs","test":true,"required-features":["gpu_feature"]}"#;
    let needle = r#""test":true}]"#;
    assert!(meta_raw.contains(needle), "{meta_raw}");
    let updated_meta = meta_raw.replacen(needle, &format!(r#""test":true}}{extra_target}]"#), 1);
    std::fs::write(&env.meta, updated_meta).unwrap();

    // Explicit `StepEnv`: 8 GiB cgroup, 4 GiB estimate -> mem_cap=2, N=2 (even if
    // ambient env has poisoned `SLIP_CI_JOBS=0` or `CARGO_TARGET_*_RUNNER`).
    let mut step_env = env.step_env();
    step_env.ci_jobs = Some("4".to_owned());
    step_env.est_rss_kb = Some((4 * 1024 * 1024).to_string());
    step_env.rss_cap_kb = Some("0".to_owned());
    step_env.cgroup_memory_max = Some(8 * (1u64 << 30));

    let wrap = env.wrapped("");
    let opts = Options { steps: vec!["test"], keep_going: false, ..Options::default() };
    let mut buf = Vec::new();
    let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &step_env, &mut buf);
    let text = String::from_utf8(buf).unwrap();
    assert!(ok, "{text}");
    assert!(text.contains("(N=2, ci_jobs=4, mem_cap=2,"), "{text}");
    assert!(
        text.contains("skipped 1 test target with disabled required-features:")
            && text.contains("fake_default::gpu_only (requires gpu_feature)"),
        "expected skipped required-features note:\n{text}"
    );
}

#[allow(dead_code)]
fn _assert_types_imported(_: &Path, _: OsString) {}

// WP-213: CLI parsing and usage-error variants for `--shard`,
// `--record-durations`, `--parallel-steps`, and `--gate-files-unchanged`.
#[test]
fn wp213_parse_args_new_flags_and_usage_errors() {
    let o = ci::parse_args(&args(&["--step", "kiln", "--shard", "2/4"])).unwrap();
    assert_eq!(o.steps, vec!["kiln"]);
    assert_eq!(o.shard, Some(ShardSpec { index: 2, total: 4 }));
    assert!(!o.parallel_steps);

    let o_rec = ci::parse_args(&args(&[
        "--step",
        "test",
        "--shard",
        "1/1",
        "--record-durations",
        "xtask/ci-shards.toml",
    ]))
    .unwrap();
    assert_eq!(o_rec.record_durations, Some(PathBuf::from("xtask/ci-shards.toml")));

    let o_par = ci::parse_args(&args(&["--parallel-steps"])).unwrap();
    assert!(o_par.parallel_steps);
    assert_eq!(o_par.steps.len(), ci::STEPS.len());

    let o_gate = ci::parse_args(&args(&["--gate-files-unchanged", "origin/main"])).unwrap();
    assert_eq!(o_gate.gate_files_unchanged.as_deref(), Some("origin/main"));
    assert!(o_gate.steps.is_empty());

    for bad in [
        &["--shard"][..],
        &["--shard", "0/4"],
        &["--shard", "5/4"],
        &["--shard", "1/0"],
        &["--shard", "bad"],
        &["--shard", "1/2", "--shard", "2/2"],
        &["--record-durations"],
        &["--record-durations", ""],
        &["--record-durations", "a.toml", "--record-durations", "b.toml"],
        &["--record-durations", "a.toml", "--shard", "1/2"],
        &["--gate-files-unchanged"],
        &["--gate-files-unchanged", ""],
        &["--gate-files-unchanged", "-bad"],
        &["--gate-files-unchanged", "main", "--gate-files-unchanged", "HEAD"],
        &["--gate-files-unchanged", "main", "--quick"],
        &["--gate-files-unchanged", "main", "--step", "fmt"],
        &["--gate-files-unchanged", "main", "--shard", "1/2"],
        &["--gate-files-unchanged", "main", "--parallel-steps"],
        &["--gate-files-unchanged", "main", "--keep-going"],
        &["--gate-files-unchanged", "main", "--record-durations", "a.toml"],
    ] {
        assert!(ci::parse_args(&args(bad)).is_err(), "expected usage error for {bad:?}");
        let (code, out, log) = run_binary(bad, "", "wp213-usage");
        assert_eq!((code, out.as_str(), log.as_str()), (Some(2), "", ""), "{bad:?}");
    }
}

fn make_sharded_fake_env(tag: &str) -> (FakeEnv, PathBuf, PathBuf) {
    let env = FakeEnv::new(tag, &[("alpha", ""), ("beta", ""), ("gamma", ""), ("ranges", "")]);
    let unsplit_log_path = env.f.path("unsplit.log");
    for name in ["alpha", "beta", "gamma"] {
        let _ = write_script(
            &env.f,
            &format!("bins/{name}"),
            &format!("echo {name} >> \"{}\"\n", unsplit_log_path.display()),
        );
    }
    let split_log_path = env.f.path("split_ran.log");
    let _ = write_script(
        &env.f,
        "bins/ranges",
        &format!(
            "if [ \"$1\" = --list ]; then\n\
               for i in 00 01 02 03 04 05 06; do echo \"ranges::case_$i: test\"; done\n\
               echo ''\n\
               echo '7 tests, 0 benchmarks'\n\
               exit 0\n\
             fi\n\
             if [ \"$1\" != --exact ]; then\n\
               echo \"expected --exact, got $*\" >&2\n\
               exit 99\n\
             fi\n\
             shift\n\
             for t in \"$@\"; do\n\
               echo \"$t\" >> \"{log}\"\n\
             done\n\
             exit 0\n",
            log = split_log_path.display()
        ),
    );
    env.f.write(
        "xtask/ci-shards.toml",
        "[splits]\n\
         \"fake_default::test::ranges\" = 4\n\
         \"stale_pkg::test::gone\" = 3\n\n\
         [durations]\n\
         \"fake_default::test::ranges\" = 313.0\n\
         \"fake_default::test::alpha\" = 40.0\n\
         \"fake_default::test::beta\" = 10.0\n\
         \"stale_pkg::test::gone\" = 999.0\n",
    );
    (env, unsplit_log_path, split_log_path)
}

// WP-213: End-to-end sharding over unsplit + split binaries:
// union across all shards runs every binary and every split test exactly once,
// doc tests run on shard 1 only, step header names the shard, and a failing
// test in one split slice fails only the owning shard.
#[test]
fn wp213_end_to_end_sharding_exact_union_and_failing_slice() {
    let (env, unsplit_log, split_log_path) = make_sharded_fake_env("wp213-shard-e2e");
    let wrap = env.wrapped("");
    let step_env = env.step_env();
    let mut doc_test_shards = Vec::new();

    for i in 1..=4 {
        let _ = std::fs::remove_file(&env.log);
        let opts = Options {
            steps: vec!["test"],
            shard: Some(ShardSpec { index: i, total: 4 }),
            ..Options::default()
        };
        let mut buf = Vec::new();
        let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &step_env, &mut buf);
        let out = String::from_utf8(buf).unwrap();
        assert!(ok, "shard {i}/4 failed:\n{out}");
        assert!(out.contains(&format!("shard {i}/4")), "step header must name shard {i}/4:\n{out}");
        if std::fs::read_to_string(&env.log).unwrap_or_default().contains("test --doc") {
            doc_test_shards.push(i);
        }
    }
    assert_eq!(doc_test_shards, vec![1], "doc tests must run on shard 1 only");

    let mut unsplit_ran: Vec<String> =
        std::fs::read_to_string(&unsplit_log).unwrap().lines().map(str::to_owned).collect();
    unsplit_ran.sort();
    assert_eq!(unsplit_ran, vec!["alpha", "beta", "gamma"]);

    let mut split_ran: Vec<String> =
        std::fs::read_to_string(&split_log_path).unwrap().lines().map(str::to_owned).collect();
    let expected_split: Vec<String> = (0..7).map(|i| format!("ranges::case_{i:02}")).collect();
    split_ran.sort();
    assert_eq!(split_ran, expected_split);

    // Failing test inside one split slice fails ONLY the owning shard.
    let _ = write_script(
        &env.f,
        "bins/ranges",
        "if [ \"$1\" = --list ]; then\n\
           for i in 00 01 02 03 04 05 06; do echo \"ranges::case_$i: test\"; done\n\
           exit 0\n\
         fi\n\
         shift\n\
         for t in \"$@\"; do\n\
           if [ \"$t\" = ranges::case_05 ]; then echo \"BOOM $t\" >&2; exit 1; fi\n\
         done\n\
         exit 0\n",
    );
    let mut failing_shards = Vec::new();
    for i in 1..=4 {
        let opts = Options {
            steps: vec!["test"],
            shard: Some(ShardSpec { index: i, total: 4 }),
            ..Options::default()
        };
        let mut buf = Vec::new();
        if !ci::run(&opts, env.f.root(), wrap.as_os_str(), &step_env, &mut buf) {
            failing_shards.push(i);
        }
    }
    assert_eq!(failing_shards.len(), 1, "exactly one shard must fail: {failing_shards:?}");
}

// WP-213: Empty shards pass and say so (skipping kiln clippy and doc tests on
// shards > 1), and `--record-durations` records full binary timings while
// preserving `[splits]`.
#[test]
fn wp213_empty_shard_passes_and_record_durations_preserves_splits() {
    let (env, _, _) = make_sharded_fake_env("wp213-empty-rec");
    let wrap = env.wrapped("");
    let step_env = env.step_env();

    let mut kiln_clippy_shards = Vec::new();
    let mut kiln_doc_shards = Vec::new();
    for i in 1..=3 {
        let _ = std::fs::remove_file(&env.log);
        let opts = Options {
            steps: vec!["kiln"],
            shard: Some(ShardSpec { index: i, total: 3 }),
            ..Options::default()
        };
        let mut buf = Vec::new();
        let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &step_env, &mut buf);
        let out = String::from_utf8(buf).unwrap();
        assert!(ok, "kiln shard {i}/3 failed:\n{out}");
        let cargo_log = std::fs::read_to_string(&env.log).unwrap_or_default();
        if cargo_log.contains("clippy ") {
            kiln_clippy_shards.push(i);
        }
        if cargo_log.contains("test --doc") {
            kiln_doc_shards.push(i);
        }
        if i > 1 {
            assert!(out.contains(&format!("kiln: shard {i}/3: 0 binaries assigned")), "{out}");
            assert!(out.contains("0 binaries)"), "{out}");
        }
    }
    assert_eq!(kiln_clippy_shards, vec![1], "kiln clippy must run on shard 1 only");
    assert_eq!(kiln_doc_shards, vec![1], "kiln doc tests must run on shard 1 only");

    let _ = write_script(&env.f, "bins/ranges", "exit 0\n");
    let rec_path = env.f.path("recorded.toml");
    env.f.write("recorded.toml", "[splits]\n\"fake_default::test::ranges\" = 4\n");
    let opts_rec = Options {
        steps: vec!["test"],
        record_durations: Some(rec_path.clone()),
        ..Options::default()
    };
    let mut buf = Vec::new();
    assert!(
        ci::run(&opts_rec, env.f.root(), wrap.as_os_str(), &step_env, &mut buf),
        "{}",
        String::from_utf8_lossy(&buf)
    );
    let cfg = ShardConfig::load(&rec_path).unwrap();
    assert_eq!(cfg.split_parts("fake_default::test::ranges"), 4);
    for name in ["alpha", "beta", "gamma", "ranges"] {
        assert!(
            cfg.duration_for(&format!("fake_default::test::{name}")).is_some(),
            "missing recorded duration for {name}: {cfg:?}"
        );
    }
}

// WP-213: `--parallel-steps` is off by default (sequential execution).
#[test]
fn wp213_parallel_steps_default_off_is_sequential() {
    let env_seq = FakeEnv::new("wp213-par-off", &[("alpha", "echo alpha-ok")]);
    env_seq.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
    let order_log = env_seq.f.path("order.log");
    let _ = write_script(
        &env_seq.f,
        "bins/alpha",
        &format!("echo test-done >> \"{}\"\n", order_log.display()),
    );
    let custom_cargo = write_script(
        &env_seq.f,
        "bin/seq-cargo",
        &format!(
            "if [ \"$1\" = xtask ] && [ \"$2\" = transform ]; then\n\
               echo \"cargo-$3\" >> \"{}\"\n\
               exit 0\n\
             fi\n\
             exec '{}' \"$@\"\n",
            order_log.display(),
            env_seq.wrapped("").display()
        ),
    );
    let opts_seq =
        ci::parse_args(&args(&["--step", "test", "--step", "transform", "--step", "clang-lint"]))
            .unwrap();
    assert!(!opts_seq.parallel_steps, "--parallel-steps must be off by default");
    let mut out_seq = Vec::new();
    assert!(ci::run(
        &opts_seq,
        env_seq.f.root(),
        custom_cargo.as_os_str(),
        &env_seq.step_env(),
        &mut out_seq
    ));
    let events: Vec<String> =
        std::fs::read_to_string(&order_log).unwrap().lines().map(str::to_owned).collect();
    assert_eq!(events, vec!["test-done", "cargo-", "cargo---clang-lint"]);
}

// WP-213: With `--parallel-steps`, `test` and `transform` truly overlap
// concurrently (verified by a two-file rendezvous barrier), while `clang-lint`
// stays ordered after `transform` and output stays in canonical gate order.
#[test]
fn wp213_parallel_steps_overlaps_transform_with_test() {
    let env_par = FakeEnv::new("wp213-par-on", &[("alpha", "")]);
    env_par.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
    let test_ready = env_par.f.path("test.ready");
    let xform_ready = env_par.f.path("xform.ready");
    let xform_done = env_par.f.path("xform.done");
    let clang_saw_xform_done = env_par.f.path("clang.saw");

    let _ = write_script(
        &env_par.f,
        "bins/alpha",
        &format!(
            ": > \"{tr}\"\n\
             i=0\n\
             while [ ! -f \"{xr}\" ]; do\n\
               i=$((i+1))\n\
               if [ \"$i\" -ge 200 ]; then echo 'rendezvous timeout in test' >&2; exit 1; fi\n\
               sleep 0.05\n\
             done\n",
            tr = test_ready.display(),
            xr = xform_ready.display()
        ),
    );
    let par_cargo = write_script(
        &env_par.f,
        "bin/par-cargo",
        &format!(
            "if [ \"$1\" = xtask ] && [ \"$2\" = transform ] && [ \"$3\" != --clang-lint ]; then\n\
               : > \"{xr}\"\n\
               i=0\n\
               while [ ! -f \"{tr}\" ]; do\n\
                 i=$((i+1))\n\
                 if [ \"$i\" -ge 200 ]; then echo 'rendezvous timeout in transform' >&2; exit 1; fi\n\
                 sleep 0.05\n\
               done\n\
               : > \"{xd}\"\n\
               exit 0\n\
             fi\n\
             if [ \"$1\" = xtask ] && [ \"$2\" = transform ] && [ \"$3\" = --clang-lint ]; then\n\
               [ -f \"{xd}\" ] && : > \"{cs}\"\n\
               exit 0\n\
             fi\n\
             exec '{}' \"$@\"\n",
            env_par.wrapped("").display(),
            xr = xform_ready.display(),
            tr = test_ready.display(),
            xd = xform_done.display(),
            cs = clang_saw_xform_done.display(),
        ),
    );

    let opts_par = ci::parse_args(&args(&[
        "--parallel-steps",
        "--step",
        "test",
        "--step",
        "transform",
        "--step",
        "clang-lint",
        "--step",
        "release",
    ]))
    .unwrap();
    let mut out_par = Vec::new();
    let ok = ci::run(
        &opts_par,
        env_par.f.root(),
        par_cargo.as_os_str(),
        &env_par.step_env(),
        &mut out_par,
    );
    let text = String::from_utf8(out_par).unwrap();
    assert!(ok, "parallel-steps rendezvous must succeed:\n{text}");
    assert!(
        clang_saw_xform_done.exists(),
        "clang-lint must run after transform to avoid shared work-dir races"
    );
    assert_eq!(
        normalise_gate_lines(&text),
        [
            "==> test",
            "test: ok (Ts; 1 binary, longest alpha Ts)",
            "==> transform",
            "transform: ok (Ts)",
            "==> clang-lint",
            "clang-lint: ok (Ts)",
            "==> release",
            "release: ok (Ts)",
            "ci: ok",
        ]
    );
}

fn git_ok(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

// WP-213: `--gate-files-unchanged <base>` passes when only non-gate files
// change, and fails whenever any of `.github/`, `xtask/ci-shards.toml`,
// `xtask/src/ci.rs`, or `xtask/src/test_runner.rs` is modified, added,
// deleted, renamed away, dirty, or untracked, or when `<base>` is invalid.
#[test]
fn wp213_gate_files_unchanged_positive_negative_dirty_and_bad_base() {
    let f = Fixture::new("gate-files-check");
    let root = f.root();
    f.write(".github/workflows/ci.yml", "name: ci\n");
    f.write("xtask/ci-shards.toml", "[splits]\n[durations]\n");
    f.write("xtask/src/ci.rs", "// ci\n");
    f.write("xtask/src/test_runner.rs", "// runner\n");
    f.write("crates/slip_model/src/lib.rs", "// model\n");

    git_ok(root, &["init", "-q"]);
    git_ok(root, &["add", "."]);
    git_ok(root, &["commit", "-q", "-m", "base"]);
    git_ok(root, &["tag", "base"]);

    let run_check = |base: &str| -> (bool, String) {
        let opts = Options { gate_files_unchanged: Some(base.to_owned()), ..Options::default() };
        let step_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
        let mut buf = Vec::new();
        let ok = ci::run(&opts, root, "/nonexistent/cargo".as_ref(), &step_env, &mut buf);
        (ok, String::from_utf8(buf).unwrap())
    };

    // 1. Positive: untouched gate files, even after modifying non-gate files and
    //    similar-prefix decoys (`.github_other/`, `xtask/src/ci_extra.rs`).
    f.write("crates/slip_model/src/lib.rs", "// model v2\n");
    f.write(".github_other/note.txt", "not .github/\n");
    f.write("xtask/src/ci_extra.rs", "// not ci.rs\n");
    git_ok(root, &["add", "."]);
    git_ok(root, &["commit", "-q", "-m", "non-gate changes"]);
    let (ok, out) = run_check("base");
    assert!(ok, "non-gate changes must pass:\n{out}");
    assert!(out.contains("gate-files-unchanged: ok (base base)"), "{out}");

    // 2. Negative: modifying each guarded file individually.
    for path in [
        ".github/workflows/ci.yml",
        "xtask/ci-shards.toml",
        "xtask/src/ci.rs",
        "xtask/src/test_runner.rs",
    ] {
        // Uncommitted dirty edit must fail.
        f.write(path, "// dirty edit\n");
        let (ok_dirty, out_dirty) = run_check("base");
        assert!(!ok_dirty, "dirty edit to {path} must fail:\n{out_dirty}");
        assert!(out_dirty.contains(&format!("changed: {path}")), "{out_dirty}");

        // Committed edit must also fail.
        git_ok(root, &["add", path]);
        git_ok(root, &["commit", "-q", "-m", &format!("touch {path}")]);
        let (ok_commit, out_commit) = run_check("base");
        assert!(!ok_commit, "committed edit to {path} must fail:\n{out_commit}");
        assert!(out_commit.contains(&format!("changed: {path}")), "{out_commit}");

        // Revert back to `base` before testing the next path.
        git_ok(root, &["checkout", "base", "--", path]);
        git_ok(root, &["commit", "-q", "-m", &format!("revert {path}")]);
        let (ok_rev, out_rev) = run_check("base");
        assert!(ok_rev, "reverted {path} must pass:\n{out_rev}");
    }

    // 3. Negative: untracked file added under `.github/workflows/`.
    f.write(".github/workflows/sneaky.yml", "name: sneaky\n");
    let (ok_untracked, out_untracked) = run_check("base");
    assert!(!ok_untracked, "untracked workflow file must fail:\n{out_untracked}");
    assert!(out_untracked.contains("changed: .github/workflows/sneaky.yml"), "{out_untracked}");
    std::fs::remove_file(f.path(".github/workflows/sneaky.yml")).unwrap();

    // 4. Negative: renaming a gate file away (`--no-renames` must still report it).
    git_ok(root, &["mv", "xtask/ci-shards.toml", "xtask/renamed-shards.toml"]);
    git_ok(root, &["commit", "-q", "-m", "rename shards away"]);
    let (ok_rename, out_rename) = run_check("base");
    assert!(!ok_rename, "renaming gate file away must fail:\n{out_rename}");
    assert!(out_rename.contains("changed: xtask/ci-shards.toml"), "{out_rename}");
    git_ok(root, &["mv", "xtask/renamed-shards.toml", "xtask/ci-shards.toml"]);
    git_ok(root, &["commit", "-q", "-m", "restore shards"]);

    // 5. Negative: invalid base revision fails closed.
    let (ok_bad, out_bad) = run_check("no-such-ref-xyz");
    assert!(!ok_bad, "invalid base must fail closed:\n{out_bad}");
    assert!(out_bad.contains("gate-files-unchanged: error:"), "{out_bad}");

    // 6. Verify `is_gate_file` boundary cases directly.
    assert!(ci::is_gate_file(".github"));
    assert!(ci::is_gate_file(".github/workflows/ci.yml"));
    assert!(ci::is_gate_file("./.github/CODEOWNERS"));
    assert!(ci::is_gate_file("xtask/ci-shards.toml"));
    assert!(ci::is_gate_file("xtask/src/ci.rs"));
    assert!(ci::is_gate_file("xtask/src/test_runner.rs"));
    assert!(!ci::is_gate_file(".github_other/ci.yml"));
    assert!(!ci::is_gate_file("xtask/src/ci.rs.bak"));
    assert!(!ci::is_gate_file("docs/ci.md"));
}

// WP-213: Checked-in Actions workflow (`.github/workflows/ci.yml`, or
// `xtask/ci/ci.yml` while awaiting coordinator placement under the workflow-scope
// fallback) and `xtask/ci-shards.toml` satisfy every WP-213 security, SHA-pinning,
// matrix-coverage, and configuration invariant.
#[test]
fn wp213_workflow_yaml_sha_pinning_and_shards_toml_invariants() {
    let root = xtask::repo_root();
    let cfg = ShardConfig::load(&root.join(test_runner::SHARDS_CONFIG_FILE))
        .expect("xtask/ci-shards.toml must parse");
    assert_eq!(cfg.split_parts("slip_kiln::test::ranges"), 4);
    assert_eq!(cfg.split_parts("slip_script::test::subject_calls"), 2);
    assert!(!cfg.durations.is_empty(), "xtask/ci-shards.toml must contain recorded durations");

    let primary = root.join(".github/workflows/ci.yml");
    let fallback = root.join("xtask/ci/ci.yml");
    let wf_path = if primary.is_file() {
        primary
    } else if fallback.is_file() {
        fallback
    } else {
        panic!("expected workflow at .github/workflows/ci.yml or xtask/ci/ci.yml");
    };
    let text = std::fs::read_to_string(&wf_path).unwrap();
    assert!(!text.contains('\t'), "YAML must not contain tab characters");

    // Every `uses:` action reference must be pinned to a full 40-hex commit SHA
    // with an inline version comment.
    let mut uses_count = 0usize;
    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(rest) =
            trimmed.strip_prefix("uses:").or_else(|| trimmed.strip_prefix("- uses:"))
        {
            uses_count += 1;
            let val = rest.trim();
            let (action_ref, comment) = val.split_once('#').unwrap_or_else(|| {
                panic!("line {}: `uses:` missing version comment: {line}", idx + 1)
            });
            assert!(!comment.trim().is_empty(), "line {}: empty version comment", idx + 1);
            let (_, sha) = action_ref
                .trim()
                .rsplit_once('@')
                .unwrap_or_else(|| panic!("line {}: `uses:` missing @<sha>: {line}", idx + 1));
            assert!(
                sha.len() == 40 && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
                "line {}: action not pinned to 40-hex commit SHA: `{sha}`",
                idx + 1
            );
        }
    }
    assert!(uses_count >= 15, "expected pinned actions across all jobs, found {uses_count}");

    // Security & policy invariants.
    assert!(text.contains("permissions:\n  contents: read\n"), "must be contents: read");
    assert!(!text.contains("pull_request_target"), "pull_request_target is forbidden");
    assert!(!text.contains("secrets."), "secrets are forbidden");
    assert!(!text.contains(": write"), "write permissions are forbidden");
    assert!(!text.contains("gh pr merge"), "workflow must never merge");
    assert!(!text.contains("auto-merge"), "workflow must never auto-merge");
    assert!(text.contains("cancel-in-progress: true"), "concurrency must cancel superseded runs");
    assert!(text.contains("submodules: recursive"), "checkout must fetch recursive submodules");
    assert!(text.contains("workflow_dispatch:"), "must allow manual dispatch");
    assert!(text.contains("SLIP_CI_JOBS:"), "must set SLIP_CI_JOBS");
    assert!(text.contains("RUST_TEST_THREADS:"), "must set RUST_TEST_THREADS");
    assert!(text.contains("SLIP_TEST_RSS_CAP_KB:"), "must set SLIP_TEST_RSS_CAP_KB");
    assert!(text.contains("unset MAKEFLAGS"), "must leave MAKEFLAGS unset on hosted runners");
    assert!(
        text.contains("needs: [quick, test, kiln, transform, clang-lint, release]"),
        "gate job must require every upstream gate job"
    );
    assert!(
        text.contains("if: always()"),
        "gate job must evaluate even on upstream failure/cancel"
    );
}
