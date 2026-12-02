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
use xtask::test_runner;

const FAKE: &str = "#!/bin/sh\n\
    [ \"$1\" = --probe ] && exit 0\n\
    echo \"$*\" >> \"$FAKE_CARGO_LOG\"\n\
    case \" $* \" in *\" $FAKE_CARGO_FAIL \"*) exit 1 ;; esac\n\
    if [ \"$1\" = xtask ] && [ \"$2\" = transform ]; then\n\
      [ -n \"$FAKE_CARGO_CLANG_LINE\" ] && printf '%s\\n' \"$FAKE_CARGO_CLANG_LINE\"\n\
      exit 0\n\
    fi\n\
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

fn host_clang_oracle_line() -> String {
    let env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    ci::probe_host(Path::new("/"), &env)
        .clang_oracle_line()
        .expect("clang++-19 must be on PATH (checked by preflight)")
}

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
            .env("FAKE_CARGO_CLANG_LINE", host_clang_oracle_line())
            .env_remove("SLIP_CI_JOBS")
            .env_remove("SLIP_CI_EST_RSS_KB")
            .env_remove("SLIP_TEST_RSS_CAP_KB")
            .env_remove("SLIP_CI_HOST_ROOT")
            .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
            .env_remove("CARGO_BUILD_TARGET")
            .env_remove("MAKEFLAGS");
        for &(var, _) in ci::FORBIDDEN_GATE_VARS {
            cmd.env_remove(var);
        }
        for var in ci::INCLUDE_PATH_ENV_VARS {
            cmd.env_remove(var);
        }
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
        let clang_line = host_clang_oracle_line().replace('\'', "'\\''");
        write_script(
            &self.f,
            "bin/wrap",
            &format!(
                "FAKE_CARGO_LOG='{}' FAKE_CARGO_FAIL='{fail}' \
                 FAKE_CARGO_META='{}' FAKE_CARGO_TEST_JSON='{}' FAKE_CARGO_KILN_JSON='{}' \
                 FAKE_CARGO_CLANG_LINE='{clang_line}' \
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
    let all = vec![
        "preflight",
        "lint",
        "fmt",
        "clippy",
        "test",
        "kiln",
        "transform",
        "clang-lint",
        "release",
    ];
    assert_eq!(steps(&[]), Ok(all));
    assert_eq!(steps(&["--quick"]), Ok(vec!["lint", "fmt", "clippy", "test"]));
    assert_eq!(
        steps(&["--step", "test", "--step", "lint", "--step", "test"]),
        Ok(vec!["lint", "test"])
    );
    assert_eq!(steps(&["--step", "preflight"]), Ok(vec!["preflight"]));
    assert_eq!(steps(&["--step", "kiln"]), Ok(vec!["kiln"]));
    assert_eq!(steps(&["--step", "clang-lint"]), Ok(vec!["clang-lint"]));
    assert_eq!(steps(&["--step", "release"]), Ok(vec!["release"]));
    assert_eq!(steps(&["--quick", "--step", "fmt"]), Ok(vec!["fmt"]));
    assert_eq!(ci::parse_args(&args(&["--keep-going"])).map(|o| o.keep_going), Ok(true));
    assert_eq!(
        ci::parse_args(&args(&["--require-no-skips", "libc++", "--require-no-skips=cmake"]))
            .map(|o| o.require_no_skips),
        Ok(vec!["libc++".to_owned(), "cmake".to_owned()])
    );
}

// §2: usage errors exit 2 and run nothing.
#[test]
fn s2_usage_errors() {
    for a in [
        &["--step"][..],
        &["--step", "nosuch"],
        &["--quick", "--step", "preflight"],
        &["--quick", "--step", "kiln"],
        &["--quick", "--step", "clang-lint"],
        &["--quick", "--step", "release"],
        &["--require-no-skips"],
        &["--require-no-skips", ""],
        &["--require-no-skips", "   "],
        &["--require-no-skips="],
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
    assert!(out.starts_with("host: "), "first line must be host banner: {out}");
    assert_eq!(
        normalise_gate_lines(&out),
        [
            "==> preflight",
            "preflight: ok (Ts)",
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
    let out = String::from_utf8(out).unwrap();
    let (first, rest) = out.split_once('\n').expect("host line + step output");
    assert!(first.starts_with("host: "), "{out}");
    assert_eq!(
        rest,
        "==> lint\ndocs/x.md:1: doc-links: link `missing.md` points at no file\nlint: FAILED\n\
         skips: none\nci: FAILED (lint)\n"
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
    let (first, rest) = out.split_once('\n').expect("host line + step output");
    assert!(first.starts_with("host: "), "{out}");
    assert!(
        rest.starts_with("==> fmt\ncannot run `/nonexistent/cargo fmt --all --check`: "),
        "{out}"
    );
    assert!(rest.ends_with("fmt: FAILED\nskips: none\nci: FAILED (fmt)\n"), "{out}");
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

/// WP-220 ruling 7: the gate does not run `slip_refactor/relocate_render`, whose cases
/// `slip_cli`'s `relocate_render_verify` runs whole; it still checks the target was
/// built, and keeps every other target (of that package too).
#[test]
fn wp220_not_in_gate_drops_relocate_render_only() {
    use std::collections::BTreeSet;
    let key = |pkg: &str, name: &str| test_runner::TargetKey {
        package_id: format!("path+file:///{pkg}#0.0.0"),
        name: name.to_owned(),
        kind: vec!["test".to_owned()],
        src_path: PathBuf::from(format!("/{pkg}/tests/{name}.rs")),
    };
    let spec = |k: test_runner::TargetKey| test_runner::BinarySpec {
        name: k.name.clone(),
        timing_key: format!("{}::{}", k.package_id, k.name),
        display_path: k.name.clone(),
        target_key: Some(k),
        executable: PathBuf::from("/bin/true"),
        args: Vec::new(),
        cwd: None,
        env: Vec::new(),
        env_remove: Vec::new(),
    };
    let mut meta = test_runner::WorkspaceMeta::default();
    for pkg in ["slip_refactor", "slip_cli", "other"] {
        let id = format!("path+file:///{pkg}#0.0.0");
        meta.packages.insert(
            id.clone(),
            test_runner::PackageMeta { id, name: pkg.to_owned(), ..Default::default() },
        );
    }
    let all = [
        key("slip_refactor", "relocate_render"),
        key("slip_refactor", "relocate_fold"),
        key("slip_cli", "relocate_render_verify"),
        key("other", "relocate_render"),
    ];
    let mut specs: Vec<_> = all.iter().cloned().map(spec).collect();
    let mut expected: BTreeSet<_> = all.iter().cloned().collect();
    let dropped = ci::drop_not_in_gate(&mut specs, &mut expected, &meta);
    assert_eq!(dropped, ["slip_refactor/relocate_render"]);
    let left: Vec<_> = specs.iter().map(|s| s.target_key.clone().unwrap()).collect();
    assert_eq!(left, all[1..]);
    assert_eq!(expected, all[1..].iter().cloned().collect());
    assert_eq!(ci::NOT_IN_GATE, [("slip_refactor", "relocate_render")]);
}

// ---------------------------------------------------------------------------
// WP-240: preflight host checks, host version banner, skip accounting, and
// `--require-no-skips`.
// ---------------------------------------------------------------------------

/// Hermetic fake host (`fake_bin/` + `fake_root/` + `kiln/.git/HEAD`) for
/// testing `preflight` and the `host:` banner without depending on the real
/// host's toolchains.
struct FakeHost {
    f: Fixture,
    bin_dir: PathBuf,
    host_root: PathBuf,
}

impl FakeHost {
    fn complete(tag: &str) -> Self {
        let f = Fixture::new(tag);
        let bin_dir = f.path("fake_bin");
        let host_root = f.path("fake_root");
        std::fs::create_dir_all(&bin_dir).unwrap();
        std::fs::create_dir_all(&host_root).unwrap();

        let stub = |rel: &str, out: &str| {
            let _ = write_script(&f, rel, &format!("echo '{out}'\nexit 0\n"));
        };
        stub("fake_bin/rustc", "rustc 1.95.0 (fake12345 2026-04-14)");
        // Distinct outputs, so the `host:` line shows each field comes from
        // its own probe (WP-240 N-F).
        stub("fake_bin/clang++-19", "Debian clang version 19.1.7 (fake clang++-19)");
        stub("fake_bin/clang-19", "Debian clang version 19.1.7 (fake clang-19)");
        stub("fake_bin/patch", "GNU patch 2.7.6");
        stub("fake_bin/df", "df (GNU coreutils) 9.4");
        stub("fake_bin/git", "git version 2.47.0");
        stub("fake_bin/python3", "Python 3.13.0");
        stub("fake_bin/cmake", "cmake version 3.31.6");
        stub("fake_bin/make", "GNU Make 4.4.1");

        f.write("fake_root/usr/lib/llvm-19/include/c++/v1/ranges", "// ranges\n");
        f.write(
            "fake_root/usr/lib/llvm-19/include/c++/v1/__config",
            "#  define _LIBCPP_VERSION 190107\n",
        );
        f.write("fake_root/usr/include/c++/14/cstddef", "// cstddef\n");
        f.write("kiln/.git/HEAD", "7445c40de03c917f23084128f8ce0601d7d8dfc2\n");

        Self { f, bin_dir, host_root }
    }

    fn step_env(&self) -> ci::StepEnv {
        let mut env = ci::StepEnv::isolated(Some(self.bin_dir.as_os_str().to_os_string()));
        env.host_root.clone_from(&self.host_root);
        env.test_root = Some(self.f.root().to_path_buf());
        env
    }
}

/// WP-240: complete fake host passes `preflight` and prints every required
/// toolchain version plus the Kiln pin on the first `host:` line.
#[test]
fn wp240_host_line_and_complete_preflight_pass() {
    let host = FakeHost::complete("wp240-complete");
    let step_env = host.step_env();
    let opts = Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    assert!(ci::run(&opts, host.f.root(), "/nonexistent/cargo".as_ref(), &step_env, &mut out));
    let text = String::from_utf8(out).unwrap();
    let first = text.lines().next().unwrap_or("");
    let expected = format!(
        "host: rustc=rustc 1.95.0 (fake12345 2026-04-14); \
         clang++-19=Debian clang version 19.1.7 (fake clang++-19); \
         clang-19=Debian clang version 19.1.7 (fake clang-19); \
         libc++=19.1.7; libstdc++=14; kiln=7445c40de; host_root={}",
        host.host_root.display()
    );
    assert_eq!(first, expected, "unexpected host line:\n{text}");
    assert!(text.contains("==> preflight\n"), "{text}");
    assert!(text.contains("preflight: ok ("), "{text}");
    assert!(text.contains("skips: none\nci: ok\n"), "{text}");
}

/// WP-240: removing EACH gate prerequisite one by one makes `preflight` fail
/// with an actionable message naming that prerequisite and the apt package(s)
/// to install, stopping the gate before `lint`.
#[test]
fn wp240_preflight_fails_for_each_missing_prerequisite() {
    let cases: &[(&str, &str, &[&str])] = &[
        (
            "no-clang",
            "fake_bin/clang++-19",
            &["`clang++-19`", "clang-19", "lld-19", "scripts/provision.sh --full"],
        ),
        (
            "no-clang-c",
            "fake_bin/clang-19",
            &["`clang-19`", "clang-19", "lld-19", "scripts/provision.sh --full"],
        ),
        (
            "no-libcxx",
            "fake_root/usr/lib/llvm-19/include/c++/v1/ranges",
            &[
                "libc++ 19 headers",
                "libc++-19-dev",
                "libc++abi-19-dev",
                "scripts/provision.sh --full",
            ],
        ),
        (
            "no-libstdcxx",
            "fake_root/usr/include/c++/14/cstddef",
            &["libstdc++", "build-essential", "scripts/provision.sh --full"],
        ),
        ("no-patch", "fake_bin/patch", &["`patch`", "patch", "scripts/provision.sh --full"]),
        ("no-df", "fake_bin/df", &["`df`", "coreutils"]),
        ("no-git", "fake_bin/git", &["`git`", "git"]),
        ("no-python3", "fake_bin/python3", &["`python3`", "python3"]),
        ("no-cmake", "fake_bin/cmake", &["`cmake`", "cmake", "scripts/provision.sh --full"]),
        (
            "no-make",
            "fake_bin/make",
            &["`make`", "make", "build-essential", "scripts/provision.sh --full"],
        ),
    ];

    for &(tag, remove_rel, needles) in cases {
        let host = FakeHost::complete(&format!("wp240-{tag}"));
        std::fs::remove_file(host.f.path(remove_rel)).unwrap();
        // Add a libc++ v1 dir under /usr/include/c++/v1 so `no-libstdcxx` also
        // proves a non-numeric `v1` dir never fools the libstdc++ probe.
        if tag == "no-libstdcxx" {
            host.f.write("fake_root/usr/include/c++/v1/cstddef", "// libc++ v1\n");
        }
        let step_env = host.step_env();
        let opts =
            Options { steps: vec!["preflight", "lint"], keep_going: false, ..Options::default() };
        let mut out = Vec::new();
        let ok = ci::run(&opts, host.f.root(), "/nonexistent/cargo".as_ref(), &step_env, &mut out);
        let text = String::from_utf8(out).unwrap();
        assert!(!ok, "{tag}: preflight must fail:\n{text}");
        assert!(text.contains("preflight: FAILED\n"), "{tag}:\n{text}");
        assert!(text.contains("ci: FAILED (preflight)\n"), "{tag}:\n{text}");
        assert!(!text.contains("==> lint"), "{tag}: must stop before lint:\n{text}");
        for needle in needles {
            assert!(text.contains(needle), "{tag}: missing `{needle}` in:\n{text}");
        }
    }
}

/// WP-240 SF-1 (probes p1 & p2): preflight MUST require `clang++-19` on `PATH`.
/// Having only `clang-19` on `PATH`, or placing `clang++-19` / `clang-19` only
/// under `/usr/lib/llvm-19/bin` (not on `PATH`), MUST fail preflight because
/// tests only resolve `clang++-19` (or `clang++`) on `PATH`.
#[test]
fn wp240_preflight_requires_clang_pp_19_on_path() {
    // p1: only `clang-19` on PATH (no `clang++-19`) -> MUST fail preflight.
    let host1 = FakeHost::complete("wp240-sf1-p1");
    std::fs::remove_file(host1.f.path("fake_bin/clang++-19")).unwrap();
    let _ = write_script(
        &host1.f,
        "fake_bin/clang-19",
        "echo 'Debian clang version 19.1.7 (c-only)'\nexit 0\n",
    );
    let env1 = host1.step_env();
    let info1 = ci::probe_host(host1.f.root(), &env1);
    assert_eq!(info1.clang_pp_19, None, "clang-19 alone must not satisfy clang++-19 probe");
    assert_eq!(info1.clang_19.as_deref(), Some("Debian clang version 19.1.7 (c-only)"));
    let line1 = ci::format_host_line(&info1);
    assert!(
        line1.contains("; clang++-19=missing; clang-19=Debian clang version 19.1.7 (c-only);"),
        "host line must report each clang from its own probe: {line1}"
    );
    let failures1 = ci::check_preflight(&info1, &env1);
    assert!(
        failures1.iter().any(|m| m.contains("`clang++-19`")),
        "only clang-19 on PATH must fail preflight: {failures1:?}"
    );
    assert!(
        !failures1.iter().any(|m| m.contains("`clang-19`")),
        "clang-19 is present on PATH so only clang++-19 should be reported: {failures1:?}"
    );

    // p2: `clang++-19` and `clang-19` only in <host_root>/usr/lib/llvm-19/bin
    // (NOT on PATH) -> MUST fail preflight for both.
    let host2 = FakeHost::complete("wp240-sf1-p2");
    std::fs::remove_file(host2.f.path("fake_bin/clang++-19")).unwrap();
    std::fs::remove_file(host2.f.path("fake_bin/clang-19")).unwrap();
    let _ = write_script(
        &host2.f,
        "fake_root/usr/lib/llvm-19/bin/clang++-19",
        "echo 'Debian clang version 19.1.7 (llvm-bin)'\nexit 0\n",
    );
    let _ = write_script(
        &host2.f,
        "fake_root/usr/lib/llvm-19/bin/clang-19",
        "echo 'Debian clang version 19.1.7 (llvm-bin)'\nexit 0\n",
    );
    let env2 = host2.step_env();
    let info2 = ci::probe_host(host2.f.root(), &env2);
    assert_eq!(info2.clang_pp_19, None, "/usr/lib/llvm-19/bin fallback must not pass preflight");
    assert_eq!(info2.clang_19, None, "/usr/lib/llvm-19/bin fallback must not pass preflight");
    let failures2 = ci::check_preflight(&info2, &env2);
    assert!(
        failures2.iter().any(|m| m.contains("`clang++-19`"))
            && failures2.iter().any(|m| m.contains("`clang-19`")),
        "clang++-19 and clang-19 off PATH must both fail preflight: {failures2:?}"
    );
}

/// WP-240 variants: failing clang stubs rejected, highest `libstdc++` version
/// chosen, worktree `kiln/.git` `gitdir:` + `packed-refs` + `SLIP_KILN_PIN`
/// override, and all 10 missing prerequisites reported together.
#[test]
fn wp240_preflight_and_host_line_variants() {
    // 1a. Broken clang++-19 (non-zero `--version`) fails preflight.
    let host3 = FakeHost::complete("wp240-bad-clang");
    let _ = write_script(&host3.f, "fake_bin/clang++-19", "exit 1\n");
    let step_env3 = host3.step_env();
    let info3 = ci::probe_host(host3.f.root(), &step_env3);
    assert_eq!(info3.clang_pp_19, None);
    assert!(info3.clang_19.is_some());
    assert!(
        ci::check_preflight(&info3, &step_env3).iter().any(|m| m.contains("`clang++-19`")),
        "failing clang++-19 stub must fail preflight"
    );

    // 1b. Broken clang-19 (non-zero `--version`) also fails preflight (N-B).
    let host3b = FakeHost::complete("wp240-bad-clang-c");
    let _ = write_script(&host3b.f, "fake_bin/clang-19", "exit 1\n");
    let step_env3b = host3b.step_env();
    let info3b = ci::probe_host(host3b.f.root(), &step_env3b);
    assert!(info3b.clang_pp_19.is_some());
    assert_eq!(info3b.clang_19, None);
    // N-F: the host line agrees with preflight's `clang-19` failure.
    let line3b = ci::format_host_line(&info3b);
    assert!(
        line3b.contains(
            "; clang++-19=Debian clang version 19.1.7 (fake clang++-19); clang-19=missing;"
        ),
        "{line3b}"
    );
    assert!(
        ci::check_preflight(&info3b, &step_env3b).iter().any(|m| m.contains("`clang-19`")),
        "failing clang-19 stub must fail preflight"
    );

    // 2. Highest libstdc++ version selected (14 > 12), directory without `cstddef` ignored.
    let host4 = FakeHost::complete("wp240-libstdcxx-multi");
    host4.f.write("fake_root/usr/include/c++/12/cstddef", "// 12\n");
    std::fs::create_dir_all(host4.f.path("fake_root/usr/include/c++/99")).unwrap();
    let step_env4 = host4.step_env();
    let info4 = ci::probe_host(host4.f.root(), &step_env4);
    assert_eq!(info4.libstdcxx.as_deref(), Some("14"));

    // 3. Worktree-style `kiln/.git` file pointing at a gitdir with `packed-refs`,
    //    plus `SLIP_KILN_PIN` env override.
    let host5 = FakeHost::complete("wp240-kiln-gitdir");
    std::fs::remove_dir_all(host5.f.path("kiln/.git")).unwrap();
    host5.f.write("kiln/.git", "gitdir: ../real_kiln_git\n");
    host5.f.write("real_kiln_git/HEAD", "ref: refs/heads/main\n");
    host5.f.write(
        "real_kiln_git/packed-refs",
        "# pack-refs\nabcdef1234567890abcdef1234567890abcdef12 refs/heads/main\n",
    );
    let mut step_env5 = host5.step_env();
    assert_eq!(ci::probe_host(host5.f.root(), &step_env5).kiln_pin.as_deref(), Some("abcdef123"));
    step_env5
        .runner_env
        .push((OsString::from("SLIP_KILN_PIN"), OsString::from("0123456789abcdef")));
    assert_eq!(ci::probe_host(host5.f.root(), &step_env5).kiln_pin.as_deref(), Some("012345678"));

    // 4. Multiple missing prerequisites are ALL reported in one preflight pass.
    let host6 = FakeHost::complete("wp240-multi-missing");
    let empty_bin = host6.f.path("empty_bin");
    let empty_root = host6.f.path("empty_root");
    std::fs::create_dir_all(&empty_bin).unwrap();
    std::fs::create_dir_all(&empty_root).unwrap();
    let mut step_env6 = ci::StepEnv::isolated(Some(empty_bin.into_os_string()));
    step_env6.host_root = empty_root;
    let info6 = ci::probe_host(host6.f.root(), &step_env6);
    let failures = ci::check_preflight(&info6, &step_env6);
    assert_eq!(failures.len(), 10, "all 10 prerequisites missing: {failures:#?}");
    let line = ci::format_host_line(&info6);
    assert!(
        line.contains("rustc=missing")
            && line.contains("; clang++-19=missing;")
            && line.contains("; clang-19=missing;")
            && line.contains("libc++=missing")
            && line.contains("libstdc++=missing"),
        "{line}"
    );
}

/// WP-240: `--quick` does NOT run `preflight`, even when the host lacks every
/// gate prerequisite (`clang-19`, `libc++`, `libstdc++`, `patch`, `df`, etc.).
#[test]
fn wp240_quick_does_not_run_preflight() {
    let env = FakeEnv::new("wp240-quick", &[("alpha", "echo alpha-ok")]);
    let wrap = env.wrapped("");
    let empty_root = env.f.path("empty_root");
    std::fs::create_dir_all(&empty_root).unwrap();
    let mut step_env = env.step_env();
    step_env.host_root = empty_root;
    // Strip clang/patch/df from PATH while keeping rustc absent too — `--quick`
    // must still skip preflight completely.
    step_env.runner_env = vec![(OsString::from("PATH"), env.f.path("empty_bin").into_os_string())];
    std::fs::create_dir_all(env.f.path("empty_bin")).unwrap();

    let opts = ci::parse_args(&args(&["--quick"])).unwrap();
    assert!(!opts.steps.contains(&"preflight"), "{opts:?}");
    let mut out = Vec::new();
    let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &step_env, &mut out);
    let text = String::from_utf8(out).unwrap();
    assert!(ok, "--quick must not run preflight:\n{text}");
    assert!(!text.contains("==> preflight"), "{text}");
    assert!(text.contains("==> lint\n"), "{text}");
    assert!(text.contains("ci: ok\n"), "{text}");
}

/// WP-240 CLI binary test: `SLIP_CI_HOST_ROOT` overrides the host root in the
/// compiled `xtask` binary so `--step preflight` fails when libc++ is absent
/// and passes when present.
#[test]
fn wp240_cli_preflight_respects_host_root_env() {
    let host = FakeHost::complete("wp240-cli-preflight");
    let env = FakeEnv::new("wp240-cli-preflight-ci", &[("alpha", "echo ok")]);

    let ok_out = env
        .xtask_cmd(&["--step", "preflight"], "")
        .env("PATH", &host.bin_dir)
        .env(ci::HOST_ROOT_ENV, &host.host_root)
        .output()
        .unwrap();
    let ok_stdout = String::from_utf8(ok_out.stdout).unwrap();
    assert_eq!(ok_out.status.code(), Some(0), "{ok_stdout}");
    assert!(ok_stdout.starts_with("host: "), "{ok_stdout}");
    assert!(ok_stdout.contains("preflight: ok ("), "{ok_stdout}");

    std::fs::remove_file(host.f.path("fake_root/usr/lib/llvm-19/include/c++/v1/ranges")).unwrap();
    let bad_out = env
        .xtask_cmd(&["--step", "preflight"], "")
        .env("PATH", &host.bin_dir)
        .env(ci::HOST_ROOT_ENV, &host.host_root)
        .output()
        .unwrap();
    let bad_stdout = String::from_utf8(bad_out.stdout).unwrap();
    assert_eq!(bad_out.status.code(), Some(1), "{bad_stdout}");
    assert!(bad_stdout.contains("libc++-19-dev"), "{bad_stdout}");
    assert!(bad_stdout.contains("ci: FAILED (preflight)"), "{bad_stdout}");
}

/// WP-240: passing tests that print `skipped:` / `SKIP` lines inside libtest's
/// `--show-output` `successes:` section have their skip lines surfaced into the
/// CI log (while noisy passing-test output stays hidden), aggregated into the
/// `skips:` summary across both `test` and `kiln` steps, and non-skip lines
/// are never miscounted.
#[test]
fn wp240_skip_accounting_surfaces_passing_skips_and_aggregates_counts() {
    let alpha_body = r"
cat <<'EOF'
running 3 tests
test non_skip_with_skipped_in_name ... ok
test skip_chmod ... ok
test skip_shm ... ok

successes:

---- non_skip_with_skipped_in_name stdout ----
verbose passing debug noise that must not spam ci log
note: cmdline skipped group at dep.h:1

---- skip_chmod stdout ----
s2_1_unlistable: skipped: uid can list chmod 0311

---- skip_shm stdout ----
skipped: /dev/shm is missing or not a file system whose lookups are trusted

successes:
    non_skip_with_skipped_in_name
    skip_chmod
    skip_shm

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
EOF
";
    let beta_body = r#"
echo "SKIP fetch_tiny: \`cmake\` is not on PATH" >&2
echo "other_test: skipped: uid can list chmod 0311" >&2
"#;
    let env = FakeEnv::new("wp240-skips", &[("alpha", alpha_body), ("beta", beta_body)]);
    // Also emit a skip from the `kiln` step binary to test cross-step aggregation.
    let _ = write_script(
        &env.f,
        "bins/kiln_check",
        &format!(
            ": > \"{m}/kiln_check\"\necho 'q2-9: verify skipped: no slip executable'\n",
            m = env.markers.display()
        ),
    );

    let out = env.xtask_cmd(&["--step", "test", "--step", "kiln"], "").output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    // Passing skip lines inside `--show-output` MUST reach the CI log.
    assert!(
        stdout.contains("s2_1_unlistable: skipped: uid can list chmod 0311"),
        "passing skip line missing from log:\n{stdout}"
    );
    assert!(
        stdout.contains(
            "skipped: /dev/shm is missing or not a file system whose lookups are trusted"
        ),
        "second passing skip line missing from log:\n{stdout}"
    );
    // Verbose non-skip output inside `successes:` MUST be suppressed.
    assert!(
        !stdout.contains("verbose passing debug noise"),
        "verbose passing output leaked into CI log:\n{stdout}"
    );
    // Final `skips:` summary counts every distinct reason accurately (5 total).
    let want_summary = concat!(
        "skips: 5 total\n",
        "  2x uid can list chmod 0311\n",
        "  1x /dev/shm is missing or not a file system whose lookups are trusted\n",
        "  1x `cmake` is not on PATH\n",
        "  1x no slip executable\n",
        "ci: ok\n",
    );
    assert!(stdout.contains(want_summary), "unexpected skips summary:\n{stdout}");
}

/// WP-240: `--require-no-skips <reason>` and `SLIP_CI_REQUIRE_NO_SKIPS` fail
/// the gate when a matching skip reason occurs and pass when absent.
#[test]
fn wp240_require_no_skips_cli_and_env() {
    let body = "echo 'skipped: uid can list chmod 0311' >&2\n\
                echo 'SKIP fetch_tiny: no cmake' >&2\n";
    let env = FakeEnv::new("wp240-req-noskip", &[("alpha", body)]);

    // 1. CLI flag matches -> fails with `ci: FAILED (skips)`.
    let fail_cli = env
        .xtask_cmd(&["--step", "test", "--require-no-skips", "chmod 0311"], "")
        .output()
        .unwrap();
    let fail_cli_out = String::from_utf8(fail_cli.stdout).unwrap();
    assert_eq!(fail_cli.status.code(), Some(1), "{fail_cli_out}");
    assert!(
        fail_cli_out.contains(
            "ci: --require-no-skips `chmod 0311` matched 1 skip(s): 1x uid can list chmod 0311"
        ),
        "{fail_cli_out}"
    );
    assert!(fail_cli_out.contains("ci: FAILED (skips)\n"), "{fail_cli_out}");

    // 2. CLI `--require-no-skips=<reason>` equals form matches too.
    let fail_eq =
        env.xtask_cmd(&["--step", "test", "--require-no-skips=no cmake"], "").output().unwrap();
    assert_eq!(fail_eq.status.code(), Some(1));

    // 3. CLI flag for an absent reason -> passes (`ci: ok`).
    let pass_cli = env
        .xtask_cmd(&["--step", "test", "--require-no-skips", "no libc++ 19 headers"], "")
        .output()
        .unwrap();
    let pass_cli_out = String::from_utf8(pass_cli.stdout).unwrap();
    assert_eq!(pass_cli.status.code(), Some(0), "{pass_cli_out}");
    assert!(pass_cli_out.contains("ci: ok\n"), "{pass_cli_out}");

    // 4. Env var `SLIP_CI_REQUIRE_NO_SKIPS` (`;`-separated): matches -> fails; absent -> passes.
    let fail_env = env
        .xtask_cmd(&["--step", "test"], "")
        .env(ci::REQUIRE_NO_SKIPS_ENV, "libc++;chmod 0311")
        .output()
        .unwrap();
    let fail_env_out = String::from_utf8(fail_env.stdout).unwrap();
    assert_eq!(fail_env.status.code(), Some(1), "{fail_env_out}");
    assert!(fail_env_out.contains("ci: FAILED (skips)\n"), "{fail_env_out}");

    let pass_env = env
        .xtask_cmd(&["--step", "test"], "")
        .env(ci::REQUIRE_NO_SKIPS_ENV, "libc++;nonexistent")
        .output()
        .unwrap();
    let pass_env_out = String::from_utf8(pass_env.stdout).unwrap();
    assert_eq!(pass_env.status.code(), Some(0), "{pass_env_out}");
    assert!(pass_env_out.contains("ci: ok\n"), "{pass_env_out}");
}

/// WP-240: unit probes for `test_runner::parse_skip_reason` and
/// `extract_and_filter_output` (passing vs failing binaries, non-skip lines).
#[test]
fn wp240_parse_skip_reason_and_filter_variants() {
    // Recognised skip formats.
    assert_eq!(
        test_runner::parse_skip_reason("skipped: no libc++ 19 headers").as_deref(),
        Some("no libc++ 19 headers")
    );
    assert_eq!(
        test_runner::parse_skip_reason("s2_1: skipped: uid can list chmod 0311").as_deref(),
        Some("uid can list chmod 0311")
    );
    assert_eq!(
        test_runner::parse_skip_reason("q2-9: verify skipped: no slip executable").as_deref(),
        Some("no slip executable")
    );
    assert_eq!(
        test_runner::parse_skip_reason("SKIP fetch_tiny: no cmake").as_deref(),
        Some("no cmake")
    );
    assert_eq!(
        test_runner::parse_skip_reason("SKIPPED g1: no clang++-19").as_deref(),
        Some("no clang++-19")
    );
    assert_eq!(
        test_runner::parse_skip_reason("skipped 1: no patch(1)").as_deref(),
        Some("no patch(1)")
    );
    assert_eq!(test_runner::parse_skip_reason("SKIP: missing env").as_deref(), Some("missing env"));

    // Non-skip lines must NEVER be misclassified.
    for non_skip in [
        "",
        "running 4 tests",
        "running 1 test",
        "test wp180_skipped_group_in_tainted_file ... ok",
        "test foo ... FAILED",
        "test bar ... ignored",
        "test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s",
        "---- skipped_test stdout ----",
        "successes:",
        "failures:",
        "note: cmdline skipped group at dep.h:1",
        "check accept: skipped (the result is refused: there is no post-image)",
        "census: skipped (--skip-census)",
    ] {
        assert_eq!(
            test_runner::parse_skip_reason(non_skip),
            None,
            "false positive skip on `{non_skip}`"
        );
    }

    // Failing binary preserves full unfiltered stdout/stderr while still counting skips.
    let raw_out = b"running 1 test\ntest a ... FAILED\n\nsuccesses:\n\n---- x stdout ----\nkeep this debug line\nskipped: some reason\n";
    let (out_f, err_f, skips_f, surfaced_f) =
        test_runner::extract_and_filter_output("bin", raw_out, b"err detail\n", false, true);
    assert_eq!(out_f, raw_out);
    assert_eq!(err_f, b"err detail\n");
    assert!(surfaced_f.is_empty());
    assert_eq!(skips_f.len(), 1);
    assert_eq!(skips_f[0].reason, "some reason");
}

/// WP-240 N-2, p3, p4, p5: item-7 skips aggregate by cause (not unit name),
/// temp paths in `disk.rs` / `one_spelling.rs` / `work_root.rs` normalize
/// cleanly, pitfalls `SKIP(T2) > 0` is counted, and glued libtest lines parse.
#[test]
fn wp240_skip_reason_normalization_item7_pitfalls_and_glued_lines() {
    // N-2 & p4: item-7 dump-limit skips aggregate by cause, NOT by individual unit name.
    assert_eq!(
        test_runner::parse_skip_reason(
            "SKIP item 7 unit (clang's dump over the limit): llvm/lib/A.cpp"
        )
        .as_deref(),
        Some("item 7 unit (clang's dump over the limit)")
    );
    assert_eq!(
        test_runner::parse_skip_reason(
            "SKIP item 7 unit (clang's dump over the limit): equal/_/wp126-fr3-fpow-22 side 0"
        )
        .as_deref(),
        Some("item 7 unit (clang's dump over the limit)")
    );

    // N-2: temp paths in disk.rs / one_spelling.rs / work_root.rs are stripped so
    // skips aggregate cleanly across binaries and temp roots.
    assert_eq!(
        test_runner::parse_skip_reason("skipped: /build/wp-240-target/tmp does not fold case")
            .as_deref(),
        Some("<dir> does not fold case")
    );
    assert_eq!(
        test_runner::parse_skip_reason(
            "skipped: cannot make a directory in /build/wp-240-target/tmp"
        )
        .as_deref(),
        Some("cannot make a directory in <dir>")
    );
    // Named system dirs (/dev/shm, /tmp) stay literal.
    assert_eq!(
        test_runner::parse_skip_reason("skipped: cannot make a directory in /dev/shm").as_deref(),
        Some("cannot make a directory in /dev/shm")
    );
    assert_eq!(
        test_runner::parse_skip_reason(
            "s5: skipped: /build/wp-240-target/tmp/slip-cdb-one-spelling-main-1 is on a case-sensitive volume, where `PROJ/src/A.cc` names no file"
        )
        .as_deref(),
        Some("<dir> is on a case-sensitive volume")
    );
    assert_eq!(
        test_runner::parse_skip_reason(
            "skipped: /build/wp-240-target/tmp/one-spelling-1 is on a volume where `inc/Foo.h` names no file"
        )
        .as_deref(),
        Some("<dir> is on a volume that does not fold case")
    );
    assert_eq!(
        test_runner::parse_skip_reason(
            "t: skipped: no volume that folds here (the folding root /build/wp-240-target/tmp/folding/slip-fold-1 and the source tree are case-sensitive)"
        )
        .as_deref(),
        Some("no volume that folds here (folding root and source tree are case-sensitive)")
    );

    // p3: pitfalls summary line with SKIP(T2) > 0 is counted; SKIP(T2) 0 is not.
    assert_eq!(
        test_runner::parse_skip_reason(
            "pitfalls: 40 rows, 120 trees: PASS 100 XFAIL 20 FAIL 0 XPASS 0 ERROR 0 SKIP(T2) 120"
        )
        .as_deref(),
        Some("pitfalls tier T2 skipped (120 trees)")
    );
    assert_eq!(
        test_runner::parse_skip_reason(
            "pitfalls: 40 rows, 120 trees: PASS 100 XFAIL 20 FAIL 0 XPASS 0 ERROR 0 SKIP(T2) 0"
        ),
        None
    );

    // p5: glued libtest line `test <name> ... <skip line>` is parsed.
    assert_eq!(
        test_runner::parse_skip_reason("test a::b ... skipped: no clang++-19").as_deref(),
        Some("no clang++-19")
    );
}

/// WP-240 MF-1(b): the gate sets `SLIP_REQUIRE_ALL=1` for both the `test` and
/// `kiln` steps (spec/harness.md §1 principle 3), whether the caller left
/// `SLIP_REQUIRE_ALL` unset or exported another value (WP-240 SF-B variant).
#[test]
fn wp240_test_and_kiln_steps_set_slip_require_all() {
    let check_req = "\
        if [ \"${SLIP_REQUIRE_ALL-}\" != 1 ]; then \
          echo \"MISSING SLIP_REQUIRE_ALL=${SLIP_REQUIRE_ALL-}\" >&2; exit 43; \
        fi\n";
    let env = FakeEnv::new("wp240-req-all", &[("check_req", check_req)]);
    let _ = write_script(
        &env.f,
        "bins/kiln_check",
        &format!(": > \"{}/kiln_check\"\n{check_req}", env.markers.display()),
    );

    for caller in [None, Some("0")] {
        for step in ["test", "kiln"] {
            let mut cmd = env.xtask_cmd(&["--step", step], "");
            match caller {
                Some(v) => cmd.env(ci::REQUIRE_ALL, v),
                None => cmd.env_remove(ci::REQUIRE_ALL),
            };
            let out = cmd.output().unwrap();
            let stdout = String::from_utf8(out.stdout).unwrap();
            assert_eq!(
                out.status.code(),
                Some(0),
                "{step} (caller {caller:?}): child test binary did not receive \
                 SLIP_REQUIRE_ALL=1:\n{stdout}"
            );
        }
    }
}

/// WP-240 N-1: `SKIP ...` lines emitted by `transform` and `clang-lint` feed
/// the `skips:` summary and `--require-no-skips`.
#[test]
fn wp240_transform_and_clang_lint_skips_feed_summary_and_require_no_skips() {
    let env = FakeEnv::new("wp240-xform-skips", &[("alpha", "echo ok")]);
    env.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
    let clang_line = host_clang_oracle_line().replace('\'', "'\\''");
    let fake_cargo = write_script(
        &env.f,
        "bin/cargo-xform-skip",
        &format!(
            "printf '%s\\n' '{clang_line}'\n\
             case \" $* \" in\n\
               *\" --clang-lint \"*) echo 'SKIP migrate/lint-case: no clang++' ;;\n\
               *\" transform \"*) echo 'SKIP rename/shared-header-case-spelling: requires a case-insensitive volume' ;;\n\
             esac\n\
             exit 0\n"
        ),
    );
    let step_env = env.step_env();

    // Both steps feed `skips:` summary.
    let opts = Options {
        steps: vec!["transform", "clang-lint"],
        keep_going: false,
        require_no_skips: Vec::new(),
    };
    let mut out = Vec::new();
    let ok = ci::run(&opts, env.f.root(), fake_cargo.as_os_str(), &step_env, &mut out);
    let text = String::from_utf8(out).unwrap();
    assert!(ok, "{text}");
    assert!(
        text.contains(
            "skips: 2 total\n  1x no clang++\n  1x requires a case-insensitive volume\nci: ok\n"
        ),
        "unexpected skips summary:\n{text}"
    );

    // `--require-no-skips` catches a skip from `transform`.
    let opts_req = Options {
        steps: vec!["transform"],
        keep_going: false,
        require_no_skips: vec!["case-insensitive".to_owned()],
    };
    let mut out2 = Vec::new();
    let ok2 = ci::run(&opts_req, env.f.root(), fake_cargo.as_os_str(), &step_env, &mut out2);
    let text2 = String::from_utf8(out2).unwrap();
    assert!(!ok2, "{text2}");
    assert!(text2.contains("ci: FAILED (skips)\n"), "{text2}");
}

/// WP-240 FR2 MF-A (promotes review-240b `p1`, kills R1d & R1e): both the
/// `test` and `kiln` steps' `cargo test --doc` invocations MUST carry
/// `SLIP_REQUIRE_ALL=1`, whether the caller left it unset or exported another
/// value (WP-240 SF-B variant).
#[test]
fn wp240_doc_tests_get_slip_require_all() {
    for caller in [None, Some("0")] {
        doc_tests_get_slip_require_all(caller);
    }
}

fn doc_tests_get_slip_require_all(caller: Option<&str>) {
    let tag = caller.map_or("unset".to_owned(), |v| format!("caller-{v}"));
    let env = FakeEnv::new(&format!("wp240-doc-req-all-{tag}"), &[("alpha", "echo alpha-ok")]);
    let doc_log = env.f.path("doc.log");
    let cargo = write_script(
        &env.f,
        "bin/cargo-doc-env",
        &format!(
            "if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
             if [ \"$1\" = test ] && [ \"$2\" = --no-run ]; then\n\
               case \" $* \" in\n\
                 *\" -p slip_kiln \"*) cat '{kiln}' ;;\n\
                 *) cat '{test}' ;;\n\
               esac\n\
               exit 0\n\
             fi\n\
             if [ \"$1\" = test ] && [ \"$2\" = --doc ]; then\n\
               echo \"$* REQUIRE_ALL=${{SLIP_REQUIRE_ALL-unset}}\" >> '{log}'\n\
             fi\n\
             exit 0\n",
            meta = env.meta.display(),
            kiln = env.kiln_json.display(),
            test = env.test_json.display(),
            log = doc_log.display(),
        ),
    );
    let mut cmd = env.xtask_cmd(&["--step", "test", "--step", "kiln"], "");
    cmd.env("CARGO", &cargo);
    match caller {
        Some(v) => cmd.env(ci::REQUIRE_ALL, v),
        None => cmd.env_remove(ci::REQUIRE_ALL),
    };
    let out = cmd.output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{tag}: stdout:\n{stdout}");
    let logged = std::fs::read_to_string(&doc_log).unwrap_or_default();
    let k = "-p slip_kiln -p slip_digest -p slip_script -p slip_refactor -p slip_cli";
    assert_eq!(
        logged,
        format!("test --doc REQUIRE_ALL=1\ntest --doc {k} REQUIRE_ALL=1\n"),
        "{tag}: doc tests must receive SLIP_REQUIRE_ALL=1 on both test and kiln steps:\n{stdout}"
    );
}

/// WP-240 FR2 MF-A bug-class audit (kills V1 & V3):
/// - `--show-output` is actually passed in argv to `test` and `kiln` binaries
///   so libtest emits passing-test `successes:` skip lines;
/// - `transform` and `clang-lint` run without `SLIP_REQUIRE_ALL`, whether the
///   caller leaves it unset or exports it (WP-240 SF-B: the gate removes it,
///   so `require: case-insensitive` stays `SKIP` and feeds `skips:` on
///   case-sensitive hosts);
/// - `SLIP_CI_REQUIRE_NO_SKIPS` splits on both `;` and `\n`.
#[test]
fn wp240_show_output_and_transform_env_contract() {
    // (a) `--show-output` in argv of both `test` and `kiln` test binaries.
    let require_show_output = "\
        found=0\n\
        for a in \"$@\"; do [ \"$a\" = --show-output ] && found=1; done\n\
        if [ \"$found\" != 1 ]; then echo \"MISSING --show-output: $*\" >&2; exit 45; fi\n\
        echo 'running 1 test'\n\
        echo 'test t ... ok'\n\
        echo ''\n\
        echo 'successes:'\n\
        echo ''\n\
        echo '---- t stdout ----'\n\
        echo 'skipped: host volume does not fold case'\n";
    let env_show = FakeEnv::new("wp240-show-output", &[("alpha", require_show_output)]);
    let _ = write_script(
        &env_show.f,
        "bins/kiln_check",
        &format!(": > \"{}/kiln_check\"\n{require_show_output}", env_show.markers.display()),
    );
    let out_show = env_show.xtask_cmd(&["--step", "test", "--step", "kiln"], "").output().unwrap();
    let stdout_show = String::from_utf8(out_show.stdout).unwrap();
    assert_eq!(
        out_show.status.code(),
        Some(0),
        "test/kiln binaries must receive --show-output:\n{stdout_show}"
    );
    assert!(
        stdout_show.contains("skips: 2 total\n  2x host volume does not fold case\n"),
        "expected skips surfaced via --show-output:\n{stdout_show}"
    );

    // (b) `transform` and `clang-lint` run WITHOUT `SLIP_REQUIRE_ALL`, whatever
    //     the caller exports (SF-B). The `xtask` binary takes the repository
    //     root from `CARGO_MANIFEST_DIR`, so the `transform` step discovers the
    //     real `tests/transform/` (non-empty), not a fixture tree (N-G).
    for caller in [None, Some("1"), Some("0")] {
        let tag = caller.map_or("unset".to_owned(), |v| format!("caller-{v}"));
        let env_xf = FakeEnv::new(&format!("wp240-xform-no-req-{tag}"), &[("alpha", "echo ok")]);
        let xf_log = env_xf.f.path("xf.log");
        let clang_line = host_clang_oracle_line().replace('\'', "'\\''");
        let xf_cargo = write_script(
            &env_xf.f,
            "bin/cargo-xf-env",
            &format!(
                "printf '%s\\n' '{clang_line}'\n\
                 echo \"$* REQUIRE_ALL=${{SLIP_REQUIRE_ALL-unset}}\" >> '{}'\nexit 0\n",
                xf_log.display()
            ),
        );
        let mut cmd = env_xf.xtask_cmd(&["--step", "transform", "--step", "clang-lint"], "");
        cmd.env("CARGO", &xf_cargo);
        match caller {
            Some(v) => cmd.env(ci::REQUIRE_ALL, v),
            None => cmd.env_remove(ci::REQUIRE_ALL),
        };
        let out_xf = cmd.output().unwrap();
        let stdout_xf = String::from_utf8(out_xf.stdout).unwrap();
        assert_eq!(out_xf.status.code(), Some(0), "{tag}: {stdout_xf}");
        let xf_logged = std::fs::read_to_string(&xf_log).unwrap_or_default();
        assert_eq!(
            xf_logged,
            "xtask transform REQUIRE_ALL=unset\nxtask transform --clang-lint REQUIRE_ALL=unset\n",
            "{tag}: transform and clang-lint must run without SLIP_REQUIRE_ALL:\n{stdout_xf}"
        );
    }

    // (c) `SLIP_CI_REQUIRE_NO_SKIPS` newline-separated entries.
    assert_eq!(
        ci::parse_require_no_skips_env(Some("  libc++ \n\n chmod 0311 ; cmake \n")),
        vec!["libc++".to_owned(), "chmod 0311".to_owned(), "cmake".to_owned()]
    );
}

/// WP-240 FR2 MF-A bug-class audit (kills V2): `PAIR_TEST_VARS`
/// (`SLIP_DIGEST_ONLY`, `SLIP_TEST_THREADS`, `SLIP_DIGEST_DERIVED`,
/// `SLIP_DIGEST_TIMES`) are stripped by `cargo_command` from EVERY cargo
/// subcommand (`fmt`, `clippy`, `test`, `kiln`, `transform`, `clang-lint`,
/// `release`), not only from test binaries.
#[test]
fn wp240_cargo_command_strips_pair_test_vars_from_all_steps() {
    // The `xtask` binary discovers the real `tests/transform/` (its root is
    // `CARGO_MANIFEST_DIR`'s parent), so the `transform` step calls cargo (N-G).
    let env_strip = FakeEnv::new("wp240-cargo-strip", &[("alpha", "echo ok")]);
    let cargo_seen = env_strip.f.path("cargo_seen.log");
    let clang_line = host_clang_oracle_line().replace('\'', "'\\''");
    let strict_cargo = write_script(
        &env_strip.f,
        "bin/cargo-strict",
        &format!(
            "for v in SLIP_DIGEST_ONLY SLIP_TEST_THREADS SLIP_DIGEST_DERIVED SLIP_DIGEST_TIMES; do\n\
               eval \"val=\\${{$v-}}\"\n\
               if [ -n \"$val\" ]; then echo \"CARGO_LEAKED $v=$val on $*\" >&2; exit 44; fi\n\
             done\n\
             echo \"$*\" >> '{seen}'\n\
             if [ \"$1\" = xtask ] && [ \"$2\" = transform ]; then printf '%s\\n' '{clang_line}'; exit 0; fi\n\
             if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
             if [ \"$1\" = test ] && [ \"$2\" = --no-run ]; then\n\
               case \" $* \" in\n\
                 *\" -p slip_kiln \"*) cat '{kiln}' ;;\n\
                 *) cat '{test}' ;;\n\
               esac\n\
               exit 0\n\
             fi\n\
             exit 0\n",
            seen = cargo_seen.display(),
            meta = env_strip.meta.display(),
            kiln = env_strip.kiln_json.display(),
            test = env_strip.test_json.display(),
        ),
    );
    let out_strip = env_strip
        .xtask_cmd(
            &[
                "--step",
                "fmt",
                "--step",
                "clippy",
                "--step",
                "test",
                "--step",
                "kiln",
                "--step",
                "transform",
                "--step",
                "clang-lint",
                "--step",
                "release",
            ],
            "",
        )
        .env("CARGO", &strict_cargo)
        .env("SLIP_DIGEST_ONLY", "narrow_only")
        .env("SLIP_TEST_THREADS", "1")
        .env("SLIP_DIGEST_DERIVED", "1")
        .env("SLIP_DIGEST_TIMES", "1")
        .output()
        .unwrap();
    let stdout_strip = String::from_utf8(out_strip.stdout).unwrap();
    let stderr_strip = String::from_utf8(out_strip.stderr).unwrap();
    assert_eq!(
        out_strip.status.code(),
        Some(0),
        "PAIR_TEST_VARS leaked into cargo subcommand:\nstdout:\n{stdout_strip}\nstderr:\n{stderr_strip}"
    );
    let seen = std::fs::read_to_string(&cargo_seen).unwrap_or_default();
    for expected_sub in [
        "fmt --all --check",
        "clippy --all-targets -- -D warnings",
        "test --doc",
        "xtask transform\n",
        "xtask transform --clang-lint",
        "check --workspace --release --all-targets",
    ] {
        assert!(seen.contains(expected_sub), "missing `{expected_sub}` in:\n{seen}");
    }
}

/// Non-empty values a caller exports for each tool override in the WP-246 tests:
/// a compiler, `slip`, Kiln resource dir, or clang flag override the gate never checked.
const WP246_NON_EMPTY_OVERRIDES: &[(&str, &str)] = &[
    ("SLIP_CLANG", "/opt/some-other-clang++"),
    ("SLIP_CLANGXX", "/opt/some-other-clang++"),
    ("SLIP_BIN", "/opt/some-other-slip"),
    ("KILN_RESOURCE_DIR", "/opt/other-kiln/resource"),
    ("CCC_OVERRIDE_OPTIONS", "x-Werror"),
];

/// Empty values for each tool override (F3: kills mutant R2 that only strips
/// non-empty values instead of unconditional `env_remove`).
const WP246_EMPTY_OVERRIDES: &[(&str, &str)] = &[
    ("SLIP_CLANG", ""),
    ("SLIP_CLANGXX", ""),
    ("SLIP_BIN", ""),
    ("KILN_RESOURCE_DIR", ""),
    ("CCC_OVERRIDE_OPTIONS", ""),
];

/// Shell text logging the tool overrides a command sees (`${VAR-unset}` prints
/// `unset` only when unset; an empty string prints empty, failing the check).
const WP246_SEEN: &str = "CLANG=${SLIP_CLANG-unset} CLANGXX=${SLIP_CLANGXX-unset} \
                          BIN=${SLIP_BIN-unset} KILN_RES=${KILN_RESOURCE_DIR-unset} \
                          CCC=${CCC_OVERRIDE_OPTIONS-unset}";

const WP246_ALL_UNSET: &str = "CLANG=unset CLANGXX=unset BIN=unset KILN_RES=unset CCC=unset";

/// WP-246 (review 240d N-I, probe `zz_d3_slip_clang_passes_through_unchecked`):
/// a caller's tool overrides (`SLIP_CLANG`, `SLIP_CLANGXX`, `SLIP_BIN`,
/// `KILN_RESOURCE_DIR`, `CCC_OVERRIDE_OPTIONS`) never reach `transform` or
/// `clang-lint`, whether exported individually, empty, or all together.
#[test]
fn wp246_slip_clang_never_reaches_transform_and_clang_lint() {
    let callers: [&[(&str, &str)]; 7] = [
        &[("SLIP_CLANG", "/opt/some-other-clang++")],
        &[("SLIP_CLANGXX", "/opt/some-other-clang++")],
        &[("SLIP_BIN", "/opt/some-other-slip")],
        &[("KILN_RESOURCE_DIR", "/opt/other-kiln/resource")],
        &[("CCC_OVERRIDE_OPTIONS", "x-Werror")],
        WP246_EMPTY_OVERRIDES,
        WP246_NON_EMPTY_OVERRIDES,
    ];
    let clang_line = host_clang_oracle_line().replace('\'', "'\\''");
    for (i, caller) in callers.iter().enumerate() {
        let env = FakeEnv::new(&format!("wp246-xform-{i}"), &[("alpha", "echo ok")]);
        let log = env.f.path("xf.log");
        let cargo = write_script(
            &env.f,
            "bin/cargo-xf-tools",
            &format!(
                "printf '%s\\n' '{clang_line}'\n\
                 echo \"$* {WP246_SEEN}\" >> '{}'\nexit 0\n",
                log.display()
            ),
        );
        // The `xtask` binary's root is the real repository, whose
        // `tests/transform/` is not empty, so `transform` calls cargo (N-G).
        let mut cmd = env.xtask_cmd(&["--step", "transform", "--step", "clang-lint"], "");
        cmd.env("CARGO", &cargo);
        for (k, v) in *caller {
            cmd.env(k, v);
        }
        let out = cmd.output().unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert_eq!(out.status.code(), Some(0), "{caller:?}: {stdout}");
        assert!(stdout.starts_with("host: "), "{caller:?}: {stdout}");
        assert_eq!(
            std::fs::read_to_string(&log).unwrap_or_default(),
            format!(
                "xtask transform {WP246_ALL_UNSET}\n\
                 xtask transform --clang-lint {WP246_ALL_UNSET}\n"
            ),
            "{caller:?}: transform and clang-lint must run without the tool overrides:\n{stdout}"
        );
    }
}

/// WP-246 bug-class audit + F2 + F3 (kills mutant R2): no cargo command of any
/// step (`fmt`, `clippy`, `test --no-run`, `metadata`, `test --doc`, `kiln`'s
/// clippy, `transform`, `clang-lint`, `release`) and no test binary of `test`
/// or `kiln` sees a caller's `SLIP_CLANG`, `SLIP_CLANGXX`, `SLIP_BIN`,
/// `KILN_RESOURCE_DIR`, or `CCC_OVERRIDE_OPTIONS` — whether exported non-empty
/// OR empty (`""`).
#[test]
fn wp246_tool_overrides_never_reach_any_cargo_command_or_test_binary() {
    let check_unset = "\
        for v in SLIP_CLANG SLIP_CLANGXX SLIP_BIN KILN_RESOURCE_DIR CCC_OVERRIDE_OPTIONS; do\n\
          eval \"set=\\${$v+x}\"\n\
          if [ -n \"$set\" ]; then eval \"echo \\\"LEAKED $v=\\${$v}\\\"\" >&2; exit 46; fi\n\
        done\n";
    let clang_line = host_clang_oracle_line().replace('\'', "'\\''");
    for (tag, caller) in
        [("non-empty", WP246_NON_EMPTY_OVERRIDES), ("empty", WP246_EMPTY_OVERRIDES)]
    {
        let env = FakeEnv::new(&format!("wp246-all-{tag}"), &[("alpha", check_unset)]);
        let _ = write_script(
            &env.f,
            "bins/kiln_check",
            &format!(": > \"{}/kiln_check\"\n{check_unset}", env.markers.display()),
        );
        let seen = env.f.path("seen.log");
        let cargo = write_script(
            &env.f,
            "bin/cargo-tools",
            &format!(
                "echo \"$1 $2 {WP246_SEEN}\" >> '{seen}'\n\
                 if [ \"$1\" = xtask ] && [ \"$2\" = transform ]; then printf '%s\\n' '{clang_line}'; exit 0; fi\n\
                 if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
                 if [ \"$1\" = test ] && [ \"$2\" = --no-run ]; then\n\
                   case \" $* \" in\n\
                     *\" -p slip_kiln \"*) cat '{kiln}' ;;\n\
                     *) cat '{test}' ;;\n\
                   esac\n\
                 fi\n\
                 exit 0\n",
                seen = seen.display(),
                meta = env.meta.display(),
                kiln = env.kiln_json.display(),
                test = env.test_json.display(),
            ),
        );
        let steps = ["fmt", "clippy", "test", "kiln", "transform", "clang-lint", "release"];
        let a: Vec<&str> = steps.iter().flat_map(|s| ["--step", s]).collect();
        let mut cmd = env.xtask_cmd(&a, "");
        cmd.env("CARGO", &cargo);
        for (k, v) in caller {
            cmd.env(k, v);
        }
        let out = cmd.output().unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{tag}: a test binary saw a tool override:\n{stdout}"
        );
        for m in ["alpha", "kiln_check"] {
            assert!(env.markers.join(m).is_file(), "{tag}: {m} did not run:\n{stdout}");
        }
        let seen = std::fs::read_to_string(&seen).unwrap_or_default();
        let mut firsts = Vec::new();
        for line in seen.lines() {
            assert!(
                line.ends_with(&format!(" {WP246_ALL_UNSET}")),
                "{tag}: a cargo command saw a tool override: {line}\n{seen}"
            );
            firsts.push(line.split(' ').take(2).collect::<Vec<_>>().join(" "));
        }
        for want in [
            "fmt --all",
            "clippy --all-targets",
            "test --no-run",
            "metadata --no-deps",
            "test --doc",
            "clippy -p",
            "xtask transform",
            "check --workspace",
        ] {
            assert!(firsts.iter().any(|f| f.starts_with(want)), "{tag}: no `{want}` in:\n{seen}");
        }
    }
}

/// WP-246 FR1 F0: both `transform` and `clang-lint` MUST emit a single
/// `clang: <resolved-abs-path> (<--version first line>)` oracle line matching
/// preflight's `clang++-19`. Missing line, wrong path (even with identical
/// version, e.g. a wrapper), wrong version (even with identical path),
/// malformed line, duplicate/spoofed lines, or missing `clang++-19` on `PATH`
/// all fail the step loudly.
#[test]
fn wp246_f0_transform_and_clang_lint_oracle_mismatch_fails_step() {
    let host_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let host_info = ci::probe_host(Path::new("/"), &host_env);
    let exp_path = host_info.clang_pp_19_path.as_ref().expect("clang++-19 path");
    let exp_ver = host_info.clang_pp_19.as_ref().expect("clang++-19 version");
    let good_line = host_info.clang_oracle_line().expect("clang oracle line");
    let wrong_path_line = format!("clang: /opt/wrap/other-clang++ ({exp_ver})");
    let wrong_ver_line =
        format!("clang: {} (Debian clang version 18.1.8 (fake))", exp_path.display());
    let malformed_line = format!("clang: {}", exp_path.display());
    let dup_lines = format!("{good_line}\n{wrong_path_line}");

    let cases: &[(&str, &str, bool, &str)] = &[
        ("matching", &good_line, true, "ci: ok"),
        ("missing", "", false, "missing clang oracle line"),
        ("wrong-path", &wrong_path_line, false, "clang oracle mismatch"),
        ("wrong-ver", &wrong_ver_line, false, "clang oracle mismatch"),
        ("malformed", &malformed_line, false, "malformed clang oracle line"),
        ("duplicate", &dup_lines, false, "multiple clang oracle lines"),
    ];

    for step in ["transform", "clang-lint"] {
        for &(tag, emitted, want_ok, want_msg) in cases {
            let env = FakeEnv::new(&format!("wp246-f0-{step}-{tag}"), &[("alpha", "echo ok")]);
            env.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
            let emitted_esc = emitted.replace('\'', "'\\''");
            let fake_cargo = write_script(
                &env.f,
                "bin/cargo-oracle",
                &format!(
                    "if [ -n '{emitted_esc}' ]; then printf '%s\\n' '{emitted_esc}'; fi\nexit 0\n"
                ),
            );
            let opts = Options { steps: vec![step], keep_going: false, ..Options::default() };
            let step_env = env.step_env();
            let mut out = Vec::new();
            let ok = ci::run(&opts, env.f.root(), fake_cargo.as_os_str(), &step_env, &mut out);
            let text = String::from_utf8(out).unwrap();
            assert_eq!(ok, want_ok, "{step}/{tag}: unexpected verdict:\n{text}");
            assert!(text.contains(want_msg), "{step}/{tag}: expected `{want_msg}` in:\n{text}");
            if !want_ok {
                assert!(
                    text.contains(&format!("{step}: FAILED"))
                        && text.contains(&format!("ci: FAILED ({step})")),
                    "{step}/{tag}: expected step failure in:\n{text}"
                );
            }
        }

        // Missing `clang++-19` on PATH fails closed even when running the step alone.
        let env = FakeEnv::new(&format!("wp246-f0-{step}-no-clang"), &[("alpha", "echo ok")]);
        env.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
        let good_esc = good_line.replace('\'', "'\\''");
        let fake_cargo = write_script(
            &env.f,
            "bin/cargo-oracle-noclang",
            &format!("printf '%s\\n' '{good_esc}'\nexit 0\n"),
        );
        let opts = Options { steps: vec![step], keep_going: false, ..Options::default() };
        let empty_bin = env.f.path("empty-bin");
        std::fs::create_dir_all(&empty_bin).unwrap();
        let step_env = ci::StepEnv::isolated(Some(empty_bin.into_os_string()));
        let mut out = Vec::new();
        let ok = ci::run(&opts, env.f.root(), fake_cargo.as_os_str(), &step_env, &mut out);
        let text = String::from_utf8(out).unwrap();
        assert!(!ok, "{step}/no-clang must fail:\n{text}");
        assert!(
            text.contains("cannot verify clang oracle: `clang++-19` is missing from PATH"),
            "{step}/no-clang:\n{text}"
        );
    }
}

fn write_minimal_clang_lint_workspace(f: &Fixture) {
    // Minimal zero-dependency workspace whose `cargo xtask` alias delegates to
    // the already-built real `xtask` binary while preserving `cargo`'s `[env]`
    // injection (exact real-cargo behavior, compiles offline in < 0.2s).
    f.write("Cargo.toml", "[workspace]\nmembers = [\"xtask\"]\nresolver = \"2\"\n");
    f.write(".cargo/config.toml", "[alias]\nxtask = \"run --quiet --package xtask --\"\n");
    f.write(
        "xtask/Cargo.toml",
        "[package]\nname = \"xtask\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    let real_xtask = env!("CARGO_BIN_EXE_xtask").replace('\\', "\\\\").replace('"', "\\\"");
    f.write(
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
    // Minimal valid `migrate` fixture for `--clang-lint`.
    f.write(
        "tests/transform/migrate/one/test.txt",
        "spec: namespace-migration §5.1\n\
         run: migrate --from legacy --to acme\n\
         state: verified\n\
         xfail: fixture only\n",
    );
    f.write("tests/transform/migrate/one/why.md", "WP-246 F0 cargo [env] test fixture.\n");
    f.write("tests/transform/migrate/one/expect.txt", "state verified\n");
    f.write(
        "tests/transform/migrate/one/pre/a.cpp",
        "namespace legacy { int f() { return 1; } }\n",
    );
    f.write("tests/transform/migrate/one/post/a.cpp", "namespace acme { int f() { return 1; } }\n");
}

/// WP-246 FR1 F0 end-to-end (review probe `zz_review-246-cargo-env.sh`):
/// a scratch `CARGO_HOME/config.toml` containing `[env] SLIP_CLANG` (both plain
/// and with `force = true`, pointing to a decoy wrapper that execs `clang++-19`
/// and therefore prints the identical `--version`!) re-injects `SLIP_CLANG`
/// into `cargo xtask transform --clang-lint` despite `ci` calling `env_remove`.
/// The gate catches the path mismatch via the oracle line and FAILS loudly;
/// once `[env]` is removed from `CARGO_HOME/config.toml`, the exact same run
/// passes (`ci: ok`).
#[test]
fn wp246_f0_cargo_env_force_slip_clang_caught_by_gate() {
    let host_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let host_info = ci::probe_host(Path::new("/"), &host_env);
    let real_clang = host_info
        .clang_pp_19_path
        .as_ref()
        .expect("clang++-19 must be on PATH (checked by preflight)");

    let f = Fixture::empty("wp246-f0-cargo-env");
    let root = f.root().canonicalize().unwrap();
    let target_dir = root.join("target");
    let cargo_home = root.join("cargo_home");
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&cargo_home).unwrap();
    write_minimal_clang_lint_workspace(&f);

    // Decoy wrapper with identical `--version` to real `clang++-19`.
    let wrap_log = root.join("wrap.log");
    let decoy = write_script(
        &f,
        "wrap/other-clang++",
        &format!(
            "echo \"$*\" >> '{}'\nexec '{}' \"$@\"\n",
            wrap_log.display(),
            real_clang.display()
        ),
    );
    let decoy_canon = root.join("wrap/other-clang++");

    let run_gate = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
        cmd.args(["ci", "--step", "clang-lint"])
            .env("CARGO", ci::cargo())
            .env("CARGO_MANIFEST_DIR", root.join("xtask"))
            .env("CARGO_HOME", &cargo_home)
            .env("CARGO_TARGET_DIR", &target_dir)
            .env("SLIP_TEST_ROOT", &root)
            .env_remove("SLIP_CLANG")
            .env_remove("SLIP_CI_HOST_ROOT")
            .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
            .env_remove("MAKEFLAGS");
        for &(var, _) in ci::FORBIDDEN_GATE_VARS {
            cmd.env_remove(var);
        }
        cmd.output().unwrap()
    };

    // 1. Plain `[env] SLIP_CLANG = "..."` AND `force = true` MUST BOTH FAIL.
    let decoy_toml = json_escape(&decoy_canon.to_string_lossy());
    for (tag, cfg) in [
        ("plain", format!("[env]\nSLIP_CLANG = \"{decoy_toml}\"\n")),
        ("force", format!("[env]\nSLIP_CLANG = {{ value = \"{decoy_toml}\", force = true }}\n")),
    ] {
        std::fs::write(cargo_home.join("config.toml"), &cfg).unwrap();
        let out = run_gate();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(1),
            "{tag}: cargo [env] SLIP_CLANG must fail the gate:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert!(
            stdout.contains("clang-lint: clang oracle mismatch:"),
            "{tag}: expected oracle mismatch error:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert!(
            stdout.contains(&decoy_canon.display().to_string()),
            "{tag}: error must name the decoy path:\n{stdout}"
        );
        assert!(
            stdout.contains("ci: FAILED (clang-lint)"),
            "{tag}: expected `ci: FAILED (clang-lint)`:\n{stdout}"
        );
        let _ = decoy; // keep path used
    }

    // 2. Project `.cargo/config.toml` `[env]` with `force = true` is ALSO caught.
    std::fs::write(cargo_home.join("config.toml"), "").unwrap();
    f.write(
        ".cargo/config.toml",
        &format!(
            "[alias]\nxtask = \"run --quiet --package xtask --\"\n\n\
             [env]\nSLIP_CLANG = {{ value = \"{decoy_toml}\", force = true }}\n"
        ),
    );
    let proj_out = run_gate();
    let proj_stdout = String::from_utf8_lossy(&proj_out.stdout);
    let proj_stderr = String::from_utf8_lossy(&proj_out.stderr);
    assert_eq!(
        proj_out.status.code(),
        Some(1),
        "project .cargo/config.toml [env] SLIP_CLANG must fail the gate:\nstdout:\n{proj_stdout}\nstderr:\n{proj_stderr}"
    );
    assert!(
        proj_stdout.contains("clang-lint: clang oracle mismatch:"),
        "project .cargo/config.toml expected oracle mismatch:\n{proj_stdout}"
    );

    // 3. Removing `[env]` from both configs lets the exact same gate run pass cleanly (`ci: ok`).
    f.write(".cargo/config.toml", "[alias]\nxtask = \"run --quiet --package xtask --\"\n");
    let ok_out = run_gate();
    let ok_stdout = String::from_utf8_lossy(&ok_out.stdout);
    let ok_stderr = String::from_utf8_lossy(&ok_out.stderr);
    assert_eq!(
        ok_out.status.code(),
        Some(0),
        "clean CARGO_HOME must pass:\nstdout:\n{ok_stdout}\nstderr:\n{ok_stderr}"
    );
    assert!(ok_stdout.contains("ci: ok\n"), "{ok_stdout}");
}

/// WP-246 FR1 F1 (review probe `zz_review-246.rs` F1 + workspace sweep):
/// every run-narrowing or verdict-softening variable (`SLIP_BLESS`,
/// `SLIP_P1_LIST`, `SLIP_CASE`, `SLIP_PITFALLS_ONLY`, `WP172_INSPECT_ITEM9`,
/// `SLIP_WP086_DUMP_LIMIT`) is refused at gate entry before `host:` or any
/// step runs — whether set to a non-empty value OR to empty string `""`, and
/// when multiple are set together.
#[test]
fn wp246_f1_forbidden_gate_vars_refused_at_entry() {
    let expected_vars = [
        "SLIP_BLESS",
        "SLIP_P1_LIST",
        "SLIP_CASE",
        "SLIP_PITFALLS_ONLY",
        "WP172_INSPECT_ITEM9",
        "SLIP_WP086_DUMP_LIMIT",
    ];
    for var in expected_vars {
        assert!(
            ci::FORBIDDEN_GATE_VARS.iter().any(|&(name, _)| name == var),
            "{var} missing from FORBIDDEN_GATE_VARS"
        );
        for value in ["1", "one-case", ""] {
            let env = FakeEnv::new("wp246-f1", &[("alpha", "echo ok")]);
            let out = env.xtask_cmd(&["--step", "test"], "").env(var, value).output().unwrap();
            let stdout = String::from_utf8(out.stdout).unwrap();
            assert_eq!(out.status.code(), Some(1), "{var}={value:?} must fail:\n{stdout}");
            assert!(
                stdout.starts_with(&format!("ci: {var}={value} is set;")),
                "{var}={value:?}: unexpected refusal:\n{stdout}"
            );
            assert!(
                stdout.ends_with(&format!("ci: FAILED ({var} is set)\n")),
                "{var}={value:?}: unexpected summary:\n{stdout}"
            );
            assert!(!stdout.contains("host: "), "{var}={value:?}: must fail before host line");
            assert_eq!(
                std::fs::read_to_string(&env.log).unwrap_or_default(),
                "",
                "{var}={value:?}: no cargo command may run"
            );
            assert!(!env.markers.join("alpha").exists(), "{var}={value:?}: no test binary may run");
        }
    }

    // Multiple forbidden variables set simultaneously are all named.
    let env = FakeEnv::new("wp246-f1-multi", &[("alpha", "echo ok")]);
    let out = env
        .xtask_cmd(&["--step", "test"], "")
        .env("SLIP_P1_LIST", "1")
        .env("SLIP_CASE", "")
        .env("SLIP_PITFALLS_ONLY", "row-1")
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    for var in ["SLIP_P1_LIST", "SLIP_CASE", "SLIP_PITFALLS_ONLY"] {
        assert!(stdout.contains(&format!("ci: {var}=")), "missing {var} in:\n{stdout}");
    }
    assert!(
        stdout.ends_with("ci: FAILED (SLIP_P1_LIST, SLIP_CASE, SLIP_PITFALLS_ONLY are set)\n"),
        "{stdout}"
    );
    assert_eq!(std::fs::read_to_string(&env.log).unwrap_or_default(), "");
}

/// WP-246 FR1 follow-ups:
/// - `host:` line records `CPATH`, `CPLUS_INCLUDE_PATH`, `C_INCLUDE_PATH` in
///   deterministic order whenever set (including empty string `""`), and omits
///   them when unset.
/// - `host:` line records `host_root=<path>` when `SLIP_CI_HOST_ROOT` is not
///   `/`, and omits `host_root=` for default `/`.
#[test]
fn wp246_host_line_records_include_env_and_non_default_host_root() {
    let f = Fixture::empty("wp246-host-line");

    // 1. Default `/` and no include vars -> no `host_root=` and no include tokens.
    let clean_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let clean_line = ci::format_host_line(&ci::probe_host(f.root(), &clean_env));
    for absent in ["host_root=", "CPATH=", "CPLUS_INCLUDE_PATH=", "C_INCLUDE_PATH="] {
        assert!(!clean_line.contains(absent), "clean host line must omit {absent}: {clean_line}");
    }

    // 2. Explicit `host_root = "/"` also omits `host_root=`.
    let mut slash_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    slash_env.host_root = PathBuf::from("/");
    let slash_line = ci::format_host_line(&ci::probe_host(f.root(), &slash_env));
    assert!(!slash_line.contains("host_root="), "default `/` must omit host_root=: {slash_line}");

    // 3. Non-`/` `host_root` adds `; host_root=<path>`.
    let mut custom_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    custom_env.host_root = PathBuf::from("/fake/sysroot");
    let custom_line = ci::format_host_line(&ci::probe_host(f.root(), &custom_env));
    assert!(
        custom_line.ends_with("; host_root=/fake/sysroot"),
        "expected `; host_root=/fake/sysroot` in: {custom_line}"
    );

    // 4. Each include var individually (non-empty and empty `""`).
    for var in ["CPATH", "CPLUS_INCLUDE_PATH", "C_INCLUDE_PATH"] {
        for val in ["/opt/inc", ""] {
            let mut inc_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
            inc_env.runner_env.push((OsString::from(var), OsString::from(val)));
            let line = ci::format_host_line(&ci::probe_host(f.root(), &inc_env));
            let want = format!("; {var}={val}");
            assert!(line.ends_with(&want), "{var}={val:?}: expected `{want}` in: {line}");
            for other in ["CPATH", "CPLUS_INCLUDE_PATH", "C_INCLUDE_PATH"] {
                if other != var {
                    assert!(
                        !line.contains(&format!("{other}=")),
                        "{var}={val:?}: unexpected {other}= in: {line}"
                    );
                }
            }
        }
    }

    // 5. All three include vars + custom `SLIP_CI_HOST_ROOT` via the real CLI binary:
    //    deterministic order `host_root`, `CPATH`, `CPLUS_INCLUDE_PATH`, `C_INCLUDE_PATH`.
    let host = FakeHost::complete("wp246-host-cli");
    let fake_env = FakeEnv::new("wp246-host-cli-ci", &[("alpha", "echo ok")]);
    let out = fake_env
        .xtask_cmd(&["--step", "preflight"], "")
        .env("PATH", &host.bin_dir)
        .env(ci::HOST_ROOT_ENV, &host.host_root)
        .env("C_INCLUDE_PATH", "/opt/c-inc")
        .env("CPATH", "/opt/all-inc")
        .env("CPLUS_INCLUDE_PATH", "/opt/cxx-inc")
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let first = stdout.lines().next().unwrap_or("");
    let want_tail = format!(
        "; host_root={}; CPATH=/opt/all-inc; CPLUS_INCLUDE_PATH=/opt/cxx-inc; C_INCLUDE_PATH=/opt/c-inc",
        host.host_root.display()
    );
    assert!(first.ends_with(&want_tail), "expected tail `{want_tail}` in:\n{first}");

    // 6. CLI binary with `SLIP_CI_HOST_ROOT="/"` omits `host_root=`.
    let out_slash =
        fake_env.xtask_cmd(&["--step", "fmt"], "").env(ci::HOST_ROOT_ENV, "/").output().unwrap();
    let stdout_slash = String::from_utf8(out_slash.stdout).unwrap();
    assert_eq!(out_slash.status.code(), Some(0), "{stdout_slash}");
    let first_slash = stdout_slash.lines().next().unwrap_or("");
    assert!(
        !first_slash.contains("host_root="),
        "SLIP_CI_HOST_ROOT=/ must omit host_root=: {first_slash}"
    );
}
