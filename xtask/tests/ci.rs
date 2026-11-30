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

/// Writes an executable shell script. A test binary (`bins/…`) behaves as a
/// libtest binary (the gate counts every one against its `--list`, by the
/// record libtest writes to `--logfile <path>`, its first two arguments):
/// the script takes them off into `$SLIP_FAKE_LOG` before `body` runs
/// ([`FAKE_LOG_ALL`] records `"$@"`). Unless `body` reads `--list` itself,
/// `--list` prints `0 tests, 0 benchmarks`, and a run that reaches the end
/// of `body` writes an empty record.
fn write_script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    const TAKE_LOG: &str = "[ \"$1\" = --logfile ] && { SLIP_FAKE_LOG=\"$2\"; shift 2; }\n";
    let full = if rel.starts_with("bins/") && !body.contains("--list") {
        format!(
            "#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{TAKE_LOG}\
             [ \"$1\" = --list ] && {{ echo '0 tests, 0 benchmarks'; exit 0; }}\n\
             {body}\n\
             if [ -n \"$SLIP_FAKE_LOG\" ]; then : > \"$SLIP_FAKE_LOG\"; fi\n"
        )
    } else if rel.starts_with("bins/") {
        format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{TAKE_LOG}{body}")
    } else {
        format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}")
    };
    f.write(rel, &full);
    let path = f.path(rel);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&path);
    path
}

/// Shell: a fake test binary's `--logfile` record of every test in `"$@"`
/// as run and passed.
const FAKE_LOG_ALL: &str = "for t in \"$@\"; do echo \"ok $t\" >> \"$SLIP_FAKE_LOG\"; done\n";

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
        // `transform` and `clang-lint` run xtask through the wrapper
        // (`wrapped` rewrites it), so the log reads `xtask transform …`.
        env.xtask = vec![self.f.path("bin/wrap").into_os_string(), OsString::from("xtask")];
        env
    }

    /// [`FakeEnv::step_env`] with `cargo` as the program `transform` and
    /// `clang-lint` run (`cargo xtask …`, as the scripts expect).
    fn step_env_with(&self, cargo: &Path) -> ci::StepEnv {
        let mut env = self.step_env();
        env.xtask = vec![cargo.as_os_str().to_os_string(), OsString::from("xtask")];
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
            .env_remove(xtask::tools::CI)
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
        &["--keep-going", "--step", "fmt", "--step", "test", "--step", "release"],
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
            "==> release",
            "release: ok (Ts)",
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

// WP-213 fix round 2 (WB1): `transform` and `clang-lint` run the gate's
// own executable (`StepEnv::xtask`, this process's), pointed at the root,
// and never cargo: `cargo xtask` would build the xtask of the tree under
// test. Without an executable the steps fail.
#[test]
fn wp213_fr2_transform_steps_run_the_gates_own_executable() {
    let from_process = ci::StepEnv::from_process();
    assert_eq!(from_process.xtask, vec![std::env::current_exe().unwrap().into_os_string()]);

    let env = FakeEnv::new("fr2-own-xtask", &[("alpha", "echo ok")]);
    env.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
    let log = env.f.path("own-xtask.log");
    let own = write_script(
        &env.f,
        "bin/own-xtask",
        &format!("echo \"$* dir=$CARGO_MANIFEST_DIR cwd=$(pwd)\" >> '{}'\n", log.display()),
    );
    let mut step_env = env.step_env();
    step_env.xtask = vec![own.into_os_string()];
    let opts = Options { steps: vec!["transform", "clang-lint"], ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(&opts, env.f.root(), "/nonexistent/cargo".as_ref(), &step_env, &mut out);
    let out = String::from_utf8(out).unwrap();
    assert!(ok, "{out}");
    let root = env.f.root().display().to_string();
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        format!(
            "transform dir={root}/xtask cwd={root}\n\
             transform --clang-lint dir={root}/xtask cwd={root}\n"
        )
    );
    assert!(!env.log.exists(), "cargo ran");

    step_env.xtask = Vec::new();
    for step in ["transform", "clang-lint"] {
        let opts = Options { steps: vec![step], ..Options::default() };
        let mut out = Vec::new();
        assert!(!ci::run(&opts, env.f.root(), "/nonexistent/cargo".as_ref(), &step_env, &mut out));
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains(": no xtask executable"), "{out}");
    }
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
// inputs without touching ambient process state. A target with
// `required-features` was skipped with a note (WP-206); since WP-213 fix
// round 2 (SF-B1) the gate refuses one that is not on TEST_TARGET_ALLOW,
// which has none, so the note is never printed today.
#[test]
fn wp206_mfa_step_env_and_sfb_required_features_note() {
    let env = FakeEnv::new("mfa-sfb", &[("alpha", "echo alpha-ok")]);
    // Inject a second `test: true` target requiring an unenabled feature into meta.json.
    let meta_raw = std::fs::read_to_string(&env.meta).unwrap();
    let original_meta = meta_raw.clone();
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
    assert!(!ok, "{text}");
    assert!(
        text.contains("`gpu_only` has `required-features = [\"gpu_feature\"]`"),
        "expected the required-features refusal:\n{text}"
    );
    assert!(!text.contains("skipped 1 test target"), "{text}");

    std::fs::write(&env.meta, original_meta).unwrap();
    let mut buf = Vec::new();
    let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &step_env, &mut buf);
    let text = String::from_utf8(buf).unwrap();
    assert!(ok, "{text}");
    assert!(text.contains("(N=2, ci_jobs=4, mem_cap=2,"), "{text}");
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
             {FAKE_LOG_ALL}\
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
           echo ''\n\
           echo '7 tests, 0 benchmarks'\n\
           exit 0\n\
         fi\n\
         shift\n\
         for t in \"$@\"; do\n\
           if [ \"$t\" = ranges::case_05 ]; then echo \"BOOM $t\" >&2; exit 1; fi\n\
         done\n\
         for t in \"$@\"; do echo \"ok $t\" >> \"$SLIP_FAKE_LOG\"; done\n\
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

    let _ = write_script(&env.f, "bins/ranges", "");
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
        &env_seq.step_env_with(&custom_cargo),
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
        &env_par.step_env_with(&par_cargo),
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

// WP-213 fix round 1 (SF1), fix round 2 (b): a slice whose `--logfile`
// record leaves out a test it named, adds one, names one twice, or is not
// written at all fails its shard and says why, whatever `test result:`
// line it prints.
#[test]
fn wp213_fr1_slice_reporting_the_wrong_count_fails() {
    let (env, _, _) = make_sharded_fake_env("wp213-slice-count");
    let wrap = env.wrapped("");
    let step_env = env.step_env();
    let forged = "echo \"test result: ok. $# passed; 0 failed; 0 ignored; 0 measured; 0 filtered \
                  out; finished in 0.00s\"\n";
    let one_fewer = format!("shift\n{FAKE_LOG_ALL}{forged}");
    let one_more = format!("{FAKE_LOG_ALL}echo 'ignored ranges::extra' >> \"$SLIP_FAKE_LOG\"\n");
    let twice = format!("{FAKE_LOG_ALL}echo \"ok $1\" >> \"$SLIP_FAKE_LOG\"\n");
    let unreadable = format!("{FAKE_LOG_ALL}echo 'passed' >> \"$SLIP_FAKE_LOG\"\n");
    for (what, run_body) in [
        ("one fewer", one_fewer.as_str()),
        ("one more, as ignored", one_more.as_str()),
        ("one twice", twice.as_str()),
        ("an unreadable line", unreadable.as_str()),
        ("no record", forged),
        ("silent", ""),
    ] {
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
                 shift\n\
                 {run_body}exit 0\n"
            ),
        );
        let mut failing = Vec::new();
        for i in 1..=4 {
            let opts = Options {
                steps: vec!["test"],
                shard: Some(ShardSpec { index: i, total: 4 }),
                ..Options::default()
            };
            let mut buf = Vec::new();
            let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &step_env, &mut buf);
            let out = String::from_utf8(buf).unwrap();
            if !ok {
                assert!(out.contains("ran the wrong number of tests"), "{what}: {out}");
                failing.push(i);
            }
        }
        // Every shard holds a slice of ranges (7 tests in 4 parts).
        assert_eq!(failing, vec![1, 2, 3, 4], "{what}");
    }
}

// WP-213 fix round 1 (SF2): `--shard 1/1` is no shard: the same output, the
// same cargo calls and the same binary invocations as no `--shard` (no
// `--list`, no `--exact`, no shard note), even when `xtask/ci-shards.toml`
// is malformed (a run without `--shard` never reads it).
#[test]
fn wp213_fr1_shard_one_of_one_is_no_shard() {
    let (env, unsplit_log, _) = make_sharded_fake_env("wp213-one-of-one");
    let ranges_log = env.f.path("ranges_args.log");
    let _ = write_script(
        &env.f,
        "bins/ranges",
        &format!("echo \"args:$*\" >> \"{}\"\n", ranges_log.display()),
    );
    let wrap = env.wrapped("");
    let step_env = env.step_env();
    let run_with = |shard: Option<ShardSpec>| {
        for p in [&env.log, &ranges_log, &unsplit_log] {
            let _ = std::fs::remove_file(p);
        }
        let opts = Options { steps: vec!["test", "kiln"], shard, ..Options::default() };
        let mut buf = Vec::new();
        let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &step_env, &mut buf);
        let out = String::from_utf8(buf).unwrap();
        let mut unsplit: Vec<String> = std::fs::read_to_string(&unsplit_log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        unsplit.sort();
        let notes: Vec<String> = out
            .lines()
            .filter(|l| l.contains("shard") || l.contains("note"))
            .map(str::to_owned)
            .collect();
        // Which binary is longest is the host's timing, not the code path.
        let lines: Vec<String> = normalise_gate_lines(&out)
            .into_iter()
            .map(|l| match l.split_once(", longest ") {
                Some((head, _)) => format!("{head}, longest …)"),
                None => l,
            })
            .collect();
        (
            ok,
            lines,
            notes,
            std::fs::read_to_string(&env.log).unwrap_or_default(),
            std::fs::read_to_string(&ranges_log).unwrap_or_default(),
            unsplit,
        )
    };
    let one = Some(ShardSpec { index: 1, total: 1 });
    let plain = run_with(None);
    assert!(plain.0, "{plain:?}");
    assert_eq!(plain.4, "args:\n", "ranges runs whole, once: {plain:?}");
    assert_eq!(run_with(one), plain);
    assert_eq!(ci::parse_args(&args(&["--shard", "1/1"])).unwrap().shard, None);

    env.f.write("xtask/ci-shards.toml", "[[[ not toml\n");
    let plain_bad = run_with(None);
    assert!(plain_bad.0, "{plain_bad:?}");
    assert_eq!(run_with(one), plain_bad);
}

// WP-213 fix round 1 (SF8): under `--parallel-steps`, a failing step in the
// overlapped lane is the one reported, the run fails and stops before
// `release`, and the lane's output (its child's included) stands under its
// own step header.
#[test]
fn wp213_fr1_parallel_steps_failure_in_each_lane() {
    let env = FakeEnv::new("wp213-par-fail", &[("alpha", "")]);
    env.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
    let par_cargo = write_script(
        &env.f,
        "bin/par-fail-cargo",
        &format!(
            "if [ \"$1\" = xtask ] && [ \"$2\" = transform ]; then\n\
               if [ \"$3\" = --clang-lint ]; then echo CLANG-LINT-CHILD-OUT; exit \"${{CLANG_RC:-0}}\"; fi\n\
               echo TRANSFORM-CHILD-OUT\n\
               exit 0\n\
             fi\n\
             exec '{}' \"$@\"\n",
            env.wrapped("").display()
        ),
    );
    let opts = ci::parse_args(&args(&[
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

    // Lane B fails (clang-lint). (In process: `transform` and `clang-lint`
    // run the gate's own executable, here the script.)
    let clang_fails = write_script(
        &env.f,
        "bin/par-clang-fails",
        &format!("CLANG_RC=1 exec '{}' \"$@\"\n", par_cargo.display()),
    );
    let mut buf = Vec::new();
    let ok = ci::run(
        &opts,
        env.f.root(),
        clang_fails.as_os_str(),
        &env.step_env_with(&clang_fails),
        &mut buf,
    );
    let text = String::from_utf8(buf).unwrap();
    assert!(!ok, "{text}");
    assert_eq!(
        normalise_gate_lines(&text),
        [
            "==> test",
            "test: ok (Ts; 1 binary, longest alpha Ts)",
            "==> transform",
            "transform: ok (Ts)",
            "==> clang-lint",
            "clang-lint: FAILED",
            "ci: FAILED (clang-lint)",
        ]
    );
    let at = |needle: &str| text.find(needle).unwrap_or_else(|| panic!("no {needle}:\n{text}"));
    assert!(at("==> transform") < at("TRANSFORM-CHILD-OUT"), "{text}");
    assert!(at("TRANSFORM-CHILD-OUT") < at("transform: ok"), "{text}");
    assert!(at("==> clang-lint") < at("CLANG-LINT-CHILD-OUT"), "{text}");
    assert!(at("CLANG-LINT-CHILD-OUT") < at("clang-lint: FAILED"), "{text}");
    assert!(!text.contains("==> release"), "{text}");

    // Lane A fails (test), lane B passes.
    let _ = write_script(&env.f, "bins/alpha", "echo alpha-boom >&2\nexit 1\n");
    let mut buf = Vec::new();
    // (Lane B may not have started when the failure stops it.)
    let step_env = env.step_env_with(&par_cargo);
    let ok = ci::run(&opts, env.f.root(), par_cargo.as_os_str(), &step_env, &mut buf);
    let text = String::from_utf8(buf).unwrap();
    assert!(!ok, "{text}");
    assert!(text.contains("test: FAILED\n"), "{text}");
    assert!(text.ends_with("ci: FAILED (test)\n"), "{text}");
    assert!(!text.contains("==> release"), "{text}");
}

// WP-213 fix round 1 (SF8): under a jobserver, the overlapped lane holds a
// byte of the fifo while its step runs (the process's implicit token is the
// first lane's), so the process never runs more jobs than it holds tokens;
// every byte is back afterwards.
#[test]
fn wp213_fr1_parallel_steps_takes_a_token_for_the_second_lane() {
    let env = FakeEnv::new("wp213-par-token", &[("alpha", "")]);
    env.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
    let fifo = env.f.path("js.fifo");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut hold = std::fs::OpenOptions::new().read(true).write(true).open(&fifo).unwrap();
    std::io::Write::write_all(&mut hold, b"+").unwrap();
    assert_eq!(slip_exec::jobserver::status(&fifo).unwrap(), 1);

    let go = env.f.path("go");
    let a_waiting = env.f.path("a.waiting");
    let b_waiting = env.f.path("b.waiting");
    let wait_go = |mark: &Path| {
        format!(
            ": > \"{m}\"\ni=0\nwhile [ ! -f \"{g}\" ]; do\n  i=$((i+1))\n  \
             if [ \"$i\" -ge 400 ]; then echo 'no go' >&2; exit 1; fi\n  sleep 0.05\ndone\n",
            m = mark.display(),
            g = go.display()
        )
    };
    let _ = write_script(&env.f, "bins/alpha", &wait_go(&a_waiting));
    let par_cargo = write_script(
        &env.f,
        "bin/par-token-cargo",
        &format!(
            "if [ \"$1\" = xtask ] && [ \"$2\" = transform ]; then\n\
               if [ \"$3\" = --clang-lint ]; then exit 0; fi\n\
               {}\
               exit 0\n\
             fi\n\
             exec '{}' \"$@\"\n",
            wait_go(&b_waiting),
            env.wrapped("").display()
        ),
    );
    let opts = ci::parse_args(&args(&[
        "--parallel-steps",
        "--step",
        "test",
        "--step",
        "transform",
        "--step",
        "clang-lint",
    ]))
    .unwrap();
    let mut step_env = env.step_env_with(&par_cargo);
    step_env.makeflags = Some(format!("-j2 --jobserver-auth=fifo:{}", fifo.display()));
    let held_while_both_ran = std::thread::scope(|s| {
        let run = s.spawn(|| {
            let mut buf = Vec::new();
            let ok = ci::run(&opts, env.f.root(), par_cargo.as_os_str(), &step_env, &mut buf);
            (ok, String::from_utf8(buf).unwrap())
        });
        let mut waited = 0;
        while !(a_waiting.exists() && b_waiting.exists()) && waited < 400 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            waited += 1;
        }
        let both = a_waiting.exists() && b_waiting.exists();
        let idle = slip_exec::jobserver::status(&fifo).unwrap();
        std::fs::write(&go, "").unwrap();
        let (ok, text) = run.join().unwrap();
        assert!(both, "both lanes must be running at once:\n{text}");
        assert!(ok, "{text}");
        idle
    });
    assert_eq!(held_while_both_ran, 0, "the second lane must hold the fifo's byte");
    assert_eq!(slip_exec::jobserver::status(&fifo).unwrap(), 1, "the byte must come back");
    drop(hold);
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

/// A git repository over the lint fixture plus the gate's own files,
/// committed and tagged `base`.
fn gate_files_repo(tag: &str) -> Fixture {
    let f = Fixture::new(tag);
    f.write(".github/workflows/ci.yml", "name: ci\n");
    f.write("xtask/ci-shards.toml", "[splits]\n[durations]\n");
    f.write("xtask/src/ci.rs", "// ci\n");
    f.write("xtask/src/test_runner.rs", "// runner\n");
    f.write("crates/slip_model/src/json.rs", "// json\n");
    f.write("crates/slip_exec/Cargo.toml", "[package]\nname = \"slip_exec\"\n");
    f.write("crates/slip_exec/src/lib.rs", "// exec\n");
    f.write("rust-toolchain.toml", "[toolchain]\nchannel = \"1.95.0\"\n");
    f.write("docs/notes.md", "notes\n");
    let root = f.root();
    git_ok(root, &["init", "-q"]);
    git_ok(root, &["config", "core.filemode", "true"]);
    git_ok(root, &["add", "."]);
    git_ok(root, &["commit", "-q", "-m", "base"]);
    git_ok(root, &["tag", "base"]);
    f
}

/// `cargo xtask ci --gate-files-unchanged <base> [--head <head>]` through
/// [`ci::run`].
fn gate_check(f: &Fixture, base: &str, head: Option<&str>) -> (bool, String) {
    let opts = Options {
        gate_files_unchanged: Some(base.to_owned()),
        gate_head: head.map(str::to_owned),
        ..Options::default()
    };
    let step_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let mut buf = Vec::new();
    let ok = ci::run(&opts, f.root(), "/nonexistent/cargo".as_ref(), &step_env, &mut buf);
    (ok, String::from_utf8(buf).unwrap())
}

fn rev(f: &Fixture, r: &str) -> String {
    let out = Command::new("git")
        .args(["rev-parse", "--verify", r])
        .current_dir(f.root())
        .output()
        .unwrap();
    assert!(out.status.success(), "rev-parse {r}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn commit_all(f: &Fixture, msg: &str) {
    git_ok(f.root(), &["add", "-A", "."]);
    git_ok(f.root(), &["commit", "-q", "--allow-empty", "-m", msg]);
}

// Every path the gate files name (spec/harness.md §2, docs/ci.md).
const GATE_FILE_EXAMPLES: &[&str] = &[
    ".github/workflows/ci.yml",
    ".cargo/config.toml",
    "xtask/ci-shards.toml",
    "xtask/src/ci.rs",
    "xtask/src/test_runner.rs",
    "xtask/src/main.rs",
    "xtask/Cargo.toml",
    "xtask/tests/new.rs",
    "Cargo.toml",
    "rust-toolchain.toml",
    "rust-toolchain",
    "crates/slip_cdb/rust-toolchain.toml",
    "rustfmt.toml",
    "crates/slip_cdb/.rustfmt.toml",
    "clippy.toml",
    "docs/.clippy.toml",
];

// WP-213 fix round 1 (W1/MF1, W2/MF2): `--gate-files-unchanged <base>` judges
// the commit HEAD: non-gate changes and decoys pass; a committed change to
// each gate file fails naming it, and its committed revert passes; a rename
// away fails (`--no-renames`); a bad base is an error. Both commit ids are
// printed.
#[test]
fn wp213_gate_files_unchanged_judges_the_commit() {
    let f = gate_files_repo("gate-files-commit");

    // Non-gate changes and decoys beside every entry.
    for decoy in [
        "crates/slip_model/src/lib.rs",
        ".github_other/note.txt",
        ".cargo_other/config.toml",
        "xtask_other/src/ci.rs",
        "crates/Cargo.toml.txt",
        "crates/slip_cdb/Cargo.toml.orig",
        "docs/rustfmt.toml.md",
        "rust-toolchain.toml.bak",
        "crates/slip_exec_other/src/lib.rs",
        "crates/slip_model/src/jso.rs",
        "crates/slip_model/json.rs",
        "docs/notes.md",
    ] {
        f.write(decoy, "// decoy\n");
    }
    commit_all(&f, "non-gate changes");
    let head = rev(&f, "HEAD");
    let base = rev(&f, "base");
    let (ok, out) = gate_check(&f, "base", None);
    assert!(ok, "non-gate changes must pass:\n{out}");
    assert_eq!(
        out,
        format!(
            "gate-files-unchanged: base base = {base}\n\
             gate-files-unchanged: head HEAD = {head}\n\
             gate-files-unchanged: head contains base: yes\n\
             gate-files-unchanged: ok (head {head} against base base)\n"
        )
    );

    for path in GATE_FILE_EXAMPLES {
        let existed = f.path(path).exists();
        f.write(path, "// gate edit\n");
        commit_all(&f, &format!("touch {path}"));
        let head = rev(&f, "HEAD");
        let (ok, out) = gate_check(&f, "base", None);
        assert!(!ok, "committed edit to {path} must fail:\n{out}");
        assert!(out.contains(&format!("gate-files-unchanged: changed: {path}\n")), "{out}");
        assert!(
            out.contains(&format!(
                "gate-files-unchanged: FAILED (1 gate file(s) changed in head {head} relative to base)"
            )),
            "{out}"
        );
        if existed {
            git_ok(f.root(), &["checkout", "base", "--", path]);
        } else {
            std::fs::remove_file(f.path(path)).unwrap();
        }
        commit_all(&f, &format!("revert {path}"));
        let (ok, out) = gate_check(&f, "base", None);
        assert!(ok, "reverted {path} must pass:\n{out}");
    }

    // A rename away is a deletion.
    git_ok(f.root(), &["mv", "xtask/ci-shards.toml", "renamed-shards.toml"]);
    commit_all(&f, "rename shards away");
    let (ok, out) = gate_check(&f, "base", None);
    assert!(!ok, "renaming a gate file away must fail:\n{out}");
    assert!(out.contains("changed: xtask/ci-shards.toml"), "{out}");
    git_ok(f.root(), &["mv", "renamed-shards.toml", "xtask/ci-shards.toml"]);
    commit_all(&f, "restore shards");

    // Mode only (W1 probe 3).
    std::fs::set_permissions(f.path("xtask/src/ci.rs"), std::fs::Permissions::from_mode(0o755))
        .unwrap();
    commit_all(&f, "mode change");
    let (ok, out) = gate_check(&f, "base", None);
    assert!(!ok, "a committed mode change must fail:\n{out}");
    assert!(out.contains("changed: xtask/src/ci.rs"), "{out}");
    std::fs::set_permissions(f.path("xtask/src/ci.rs"), std::fs::Permissions::from_mode(0o644))
        .unwrap();
    commit_all(&f, "mode back");
    assert!(gate_check(&f, "base", None).0);

    for bad in ["no-such-ref-xyz", "-bad"] {
        let (ok, out) = gate_check(&f, bad, None);
        assert!(!ok, "invalid base must fail closed:\n{out}");
        assert!(out.starts_with("gate-files-unchanged: error:"), "{out}");
    }
    let (ok, out) = gate_check(&f, "base", Some("no-such-head"));
    assert!(!ok);
    assert!(out.starts_with("gate-files-unchanged: error: cannot resolve head"), "{out}");
}

/// A gate file and how to make the tree differ from HEAD there.
type MakeDirty<'a> = (&'a str, &'a dyn Fn(&Fixture));

// WP-213 fix round 1 (W1/MF1 probes 1 and 2): when the commits agree, a tree
// that differs from the judged commit under the gate files is refused, so
// the verdict is about the commit; when the commit changed a gate file, a
// working tree reverted to base does not hide it.
#[test]
fn wp213_fr1_gate_files_dirty_tree_is_refused() {
    let f = gate_files_repo("gate-files-dirty");
    let refused = |out: &str, path: &str| {
        out.starts_with("gate-files-unchanged: error: the index or working tree differs from head")
            && out.contains(path)
    };

    // Probe 1: a committed change hidden by a working-tree revert.
    f.write("xtask/src/ci.rs", "// changed in the commit\n");
    commit_all(&f, "change ci.rs");
    f.write("xtask/src/ci.rs", "// ci\n");
    let (ok, out) = gate_check(&f, "base", None);
    assert!(!ok, "a committed change hidden by the working tree must fail:\n{out}");
    assert!(out.contains("gate-files-unchanged: changed: xtask/src/ci.rs"), "{out}");
    git_ok(f.root(), &["checkout", "base", "--", "xtask/src/ci.rs"]);
    commit_all(&f, "revert ci.rs");
    assert!(gate_check(&f, "base", None).0);

    // An unstaged edit, an index-only edit (probe 2), an unstaged mode
    // change, an untracked file and an ignored file under the gate files.
    let cases: &[MakeDirty<'_>] = &[
        ("xtask/src/ci.rs", &|f| f.write("xtask/src/ci.rs", "// unstaged\n")),
        ("xtask/src/test_runner.rs", &|f| {
            f.write("xtask/src/test_runner.rs", "// staged\n");
            git_ok(f.root(), &["add", "xtask/src/test_runner.rs"]);
            f.write("xtask/src/test_runner.rs", "// runner\n");
        }),
        ("xtask/src/ci.rs", &|f| {
            std::fs::set_permissions(
                f.path("xtask/src/ci.rs"),
                std::fs::Permissions::from_mode(0o755),
            )
            .unwrap();
        }),
        (".cargo/config.toml", &|f| f.write(".cargo/config.toml", "[target.x]\nrunner = \"y\"\n")),
        ("crates/slip_cdb/rustfmt.toml", &|f| {
            f.write(".git/info/exclude", "rustfmt.toml\n");
            f.write("crates/slip_cdb/rustfmt.toml", "max_width = 1\n");
        }),
        (".github/workflows/local.yml", &|f| {
            f.write(".git/info/exclude", ".github/workflows/local.yml\n");
            f.write(".github/workflows/local.yml", "name: local\n");
        }),
    ];
    for (path, make_dirty) in cases {
        make_dirty(&f);
        let (ok, out) = gate_check(&f, "base", None);
        assert!(!ok, "a dirty {path} must be refused:\n{out}");
        assert!(refused(&out, path), "{out}");
        // Clean up: back to HEAD, untracked and ignored files gone.
        git_ok(f.root(), &["reset", "-q", "--hard", "HEAD"]);
        git_ok(f.root(), &["clean", "-q", "-f", "-d", "-x"]);
        f.write(".git/info/exclude", "");
        let (ok, out) = gate_check(&f, "base", None);
        assert!(ok, "after cleaning {path}:\n{out}");
    }

    // Dirty files outside the gate files do not matter.
    f.write("docs/notes.md", "dirty\n");
    f.write("untracked.txt", "x\n");
    let (ok, out) = gate_check(&f, "base", None);
    assert!(ok, "non-gate dirt must pass:\n{out}");
}

// WP-213 fix round 1 (W1/MF1): `--head <rev>` names the judged commit, which
// need not be HEAD; the output prints its id.
#[test]
fn wp213_fr1_gate_files_head_names_the_commit() {
    let f = gate_files_repo("gate-files-head");
    git_ok(f.root(), &["checkout", "-q", "-b", "pr"]);
    f.write("docs/notes.md", "pr notes\n");
    commit_all(&f, "pr: docs only");
    let pr_clean = rev(&f, "HEAD");
    f.write("xtask/src/ci.rs", "// pr changes the gate\n");
    commit_all(&f, "pr: gate change");
    let pr_gate = rev(&f, "HEAD");
    git_ok(f.root(), &["checkout", "-q", "base"]);

    // Judged from base's checkout: the clean commit passes and is named.
    let (ok, out) = gate_check(&f, "base", Some(&pr_clean));
    assert!(ok, "{out}");
    assert!(
        out.contains(&format!("gate-files-unchanged: head {pr_clean} = {pr_clean}\n")),
        "{out}"
    );
    assert!(out.contains(&format!("ok (head {pr_clean} against base base)")), "{out}");

    // The gate-changing commit fails although HEAD (base) is clean.
    let (ok, out) = gate_check(&f, "base", Some("pr"));
    assert!(!ok, "{out}");
    assert!(out.contains(&format!("gate-files-unchanged: head pr = {pr_gate}\n")), "{out}");
    assert!(out.contains("changed: xtask/src/ci.rs"), "{out}");

    // HEAD on the gate change, judging the clean commit: the tree on disk
    // is not that commit under the gate files, so it is refused.
    git_ok(f.root(), &["checkout", "-q", "pr"]);
    let (ok, out) = gate_check(&f, "base", Some(&pr_clean));
    assert!(!ok, "{out}");
    assert!(out.contains("differs from head"), "{out}");
    assert!(out.contains("xtask/src/ci.rs"), "{out}");
}

// WP-213 fix round 2, variant `Cargo.lock` under (c): `Cargo.lock` is no
// gate file, but a change to an entry in `xtask`'s closure (what a local
// gate's judge is built from) fails `--gate-files-unchanged`; a change to
// any other entry passes.
#[test]
fn wp213_fr2_gate_files_cargo_lock_of_the_judge() {
    let lock = |libc: &str, other: &str| {
        format!(
            "version = 4\n\n[[package]]\nname = \"libc\"\nversion = \"{libc}\"\n\
             source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\n\
             [[package]]\nname = \"other\"\nversion = \"{other}\"\n\n\
             [[package]]\nname = \"slip_exec\"\nversion = \"0.1.0\"\n\
             dependencies = [\n \"libc\",\n \"slip_model\",\n]\n\n\
             [[package]]\nname = \"slip_model\"\nversion = \"0.1.0\"\n\n\
             [[package]]\nname = \"xtask\"\nversion = \"0.1.0\"\n\
             dependencies = [\n \"slip_exec\",\n]\n"
        )
    };
    let closure = ci::judge_closure(&lock("0.2.1", "1.0.0"));
    assert_eq!(
        closure.keys().map(String::as_str).collect::<Vec<_>>(),
        ["libc 0.2.1", "slip_exec 0.1.0", "slip_model 0.1.0", "xtask 0.1.0"]
    );
    let f = gate_files_repo("gate-files-lock");
    f.write("Cargo.lock", &lock("0.2.1", "1.0.0"));
    commit_all(&f, "lock");
    git_ok(f.root(), &["tag", "-f", "base"]);
    f.write("Cargo.lock", &lock("0.2.1", "2.0.0"));
    commit_all(&f, "bump a crate outside the judge's closure");
    let (ok, out) = gate_check(&f, "base", None);
    assert!(ok, "{out}");
    f.write("Cargo.lock", &lock("0.2.9", "2.0.0"));
    commit_all(&f, "bump libc, in the judge's closure");
    let (ok, out) = gate_check(&f, "base", None);
    assert!(!ok, "{out}");
    assert!(out.contains(&format!("changed: {}\n", ci::JUDGE_LOCK)), "{out}");
}

// WP-213 fix round 2 (N-B2): the verdict is about the head; whether the head
// contains the base is printed (`git merge-base --is-ancestor`), and does not
// change the verdict.
#[test]
fn wp213_fr2_gate_files_says_whether_head_contains_base() {
    let f = gate_files_repo("gate-files-ancestor");
    git_ok(f.root(), &["checkout", "-q", "-b", "pr"]);
    f.write("docs/notes.md", "pr notes\n");
    commit_all(&f, "pr: docs only");
    git_ok(f.root(), &["checkout", "-q", "base"]);
    git_ok(f.root(), &["checkout", "-q", "-b", "trunk"]);
    f.write("docs/other.md", "main moves\n");
    commit_all(&f, "main moves on");
    git_ok(f.root(), &["checkout", "-q", "pr"]);
    let yes = "gate-files-unchanged: head contains base: yes\n";
    let no = "gate-files-unchanged: head contains base: no (the verdict is about head alone, \
              not head merged with base)\n";
    let (ok, out) = gate_check(&f, "base", None);
    assert!(ok && out.contains(yes) && !out.contains(no), "{out}");
    let (ok, out) = gate_check(&f, "trunk", None);
    assert!(ok && out.contains(no) && !out.contains(yes), "{out}");
    git_ok(f.root(), &["merge", "-q", "--no-edit", "trunk"]);
    let (ok, out) = gate_check(&f, "trunk", None);
    assert!(ok && out.contains(yes), "{out}");
}

// WP-213 fix round 2 (WB2), re-check b's probes: rustup reads a legacy
// `rust-toolchain` before `rust-toolchain.toml`, and both in any parent
// directory, so both are gate files at any depth; and paths match with
// ASCII case folded, since a case-insensitive checkout reads
// `.CARGO/config` as `.cargo/config`.
#[test]
fn wp213_fr2_legacy_toolchain_and_case_variants() {
    for path in [
        "rust-toolchain",
        "crates/slip_cdb/rust-toolchain",
        "sub/rust-toolchain.toml",
        ".CARGO/config",
        ".Cargo/config.toml",
        "XTASK/src/ci.rs",
        "Xtask/Cargo.toml",
        "RUST-TOOLCHAIN.toml",
        "Rust-Toolchain",
        "Rustfmt.toml",
        "docs/CLIPPY.TOML",
        ".GITHUB/workflows/ci.yml",
        "CARGO.TOML",
    ] {
        assert!(ci::is_gate_file(path), "{path} must be a gate file");
    }
    for path in ["rust-toolchain.md", "sub/my-rust-toolchain", "CARGO.lock", "XTASKS/a"] {
        assert!(!ci::is_gate_file(path), "{path} must not be a gate file");
    }
    for (what, path, text) in [
        ("legacy toolchain", "rust-toolchain", "1.80.0\n"),
        ("case variant", ".CARGO/config", "[alias]\nxtask = \"version\"\n"),
    ] {
        let f = gate_files_repo(&format!("fr2-{}", what.replace(' ', "-")));
        f.write(path, text);
        commit_all(&f, what);
        let (ok, out) = gate_check(&f, "base", None);
        assert!(!ok, "{what}: {out}");
        assert!(out.contains(&format!("gate-files-unchanged: changed: {path}\n")), "{out}");
        // Untracked, in the tree only: the dirty check folds case too.
        let g = gate_files_repo(&format!("fr2-{}-dirty", what.replace(' ', "-")));
        g.write(path, text);
        let (ok, out) = gate_check(&g, "base", None);
        assert!(!ok && out.contains("differs from head"), "{what} (untracked): {out}");
        // Ignored, in the tree only.
        let h = gate_files_repo(&format!("fr2-{}-ignored", what.replace(' ', "-")));
        h.write(".git/info/exclude", &format!("{path}\n"));
        h.write(path, text);
        let (ok, out) = gate_check(&h, "base", None);
        assert!(!ok && out.contains("differs from head"), "{what} (ignored): {out}");
    }
}

// WP-213 fix round 1 (W2/MF2): the gate-file set and its boundaries. The W2
// probe: a `.cargo/config.toml` runner (any file under `.cargo/`) is a gate
// file. Fix round 2 (WB1): xtask's dependencies are not (the judge on
// Actions is built from the base commit).
#[test]
fn wp213_fr1_gate_file_set() {
    for path in GATE_FILE_EXAMPLES {
        assert!(ci::is_gate_file(path), "{path} must be a gate file");
        assert!(ci::is_gate_file(&format!("./{path}")), "./{path} must be a gate file");
    }
    for dir in [".github", ".cargo", "xtask"] {
        assert!(ci::is_gate_file(dir), "{dir}");
    }
    for path in [
        ".github_other/ci.yml",
        ".cargo_other/config.toml",
        "xtask_other/src/ci.rs",
        "crates/xtask/src/lib.rs",
        "crates/Cargo.toml",
        "crates/slip_cdb/Cargo.toml",
        "docs/rustfmt.toml.md",
        "docs/my-rustfmt.toml",
        "docs/xclippy.toml",
        "crates/slip_exec/src/lib.rs",
        "crates/slip_exec/build.rs",
        "crates/slip_model/src/json.rs",
        "crates/slip_model/src/lib.rs",
        "crates/slip_verify/build.rs",
        "docs/ci.md",
        "Cargo.lock",
    ] {
        assert!(!ci::is_gate_file(path), "{path} must not be a gate file");
    }
}

// WP-213 fix round 3, WC2 (re-check c's probe `unicode_fold_gate_file`,
// adopted): a case-insensitive file system folds Unicode case and
// normalization, so a path that is not ASCII is a gate file whatever it
// names (fail closed): U+017F (long s), U+212A (Kelvin sign), decomposed
// (NFD) and composed spellings, and names no gate file would match. A
// commit adding one fails `--gate-files-unchanged`.
#[test]
fn wp213_fr3_non_ascii_paths_are_gate_files() {
    for path in [
        "xta\u{17f}k/src/ci.rs",
        "xtas\u{212a}/src/ci.rs",
        "ru\u{17f}t-toolchain",
        "ru\u{17f}tfmt.toml",
        "crates/slip_cdb/ru\u{17f}t-toolchain.toml",
        ".\u{212a}argo/config.toml",
        // NFD and NFC spellings of one name, and a name of no gate file.
        "docs/cafe\u{301}.md",
        "docs/caf\u{e9}.md",
        "crates/slip_cdb/src/\u{e9}.rs",
    ] {
        assert!(ci::is_gate_file(path), "{} must be a gate file", path.escape_default());
    }
    assert!(!ci::is_gate_file("docs/cafe.md"));

    let f = gate_files_repo("gate-files-unicode");
    f.write("xta\u{17f}k/src/ci.rs", "// FAKE\n");
    commit_all(&f, "long s");
    let (ok, out) = gate_check(&f, "base", None);
    assert!(!ok, "{out}");
    assert!(out.contains("changed: xta\u{17f}k/src/ci.rs"), "{out}");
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
    assert!(
        text.contains("cancel-in-progress: ${{ github.ref != 'refs/heads/main' }}"),
        "concurrency cancels superseded runs except on main"
    );
    assert!(text.contains("submodules: recursive"), "checkout must fetch recursive submodules");
    assert!(text.contains("workflow_dispatch:"), "must allow manual dispatch");
    assert!(
        text.contains(
            "on:\n  pull_request:\n    branches: [main, zz/213-proof-base]\n  push:\n    branches: [main]\n"
        ),
        "triggers: pull requests to main and pushes to main only"
    );
    assert!(text.contains("SLIP_CI_JOBS:"), "must set SLIP_CI_JOBS");
    assert!(text.contains("RUST_TEST_THREADS:"), "must set RUST_TEST_THREADS");
    assert!(text.contains("SLIP_CI: \"1\""), "tests needing installed tools must not skip");
    // WP-213 fix round 1: no per-binary RSS cap on Actions (SF3), and the
    // target directory is cargo's own (no env! of CARGO_TARGET_DIR).
    assert!(!text.contains("SLIP_TEST_RSS_CAP_KB"), "Actions has no RSS cap wrapper");
    assert!(!text.contains("CARGO_TARGET_DIR"), "CARGO_TARGET_DIR must not be set");
    assert!(text.contains("unset MAKEFLAGS"), "must leave MAKEFLAGS unset on hosted runners");

    // The gate-files job judges the commit against main (MF1).
    assert!(text.contains(
        "\"$JUDGE\" ci --gate-files-unchanged origin/zz/213-proof-base --head \"$HEAD_SHA\""
    ));
    assert!(
        text.contains("needs: [gate-files, quick, test, kiln, transform, clang-lint, release]"),
        "gate job must require every upstream gate job"
    );
    assert!(
        text.contains("if: always()"),
        "gate job must evaluate even on upstream failure/cancel"
    );
}

/// The workflow's jobs: (id, lines), by the two-space indentation of a
/// job's key under `jobs:`.
fn workflow_jobs(text: &str) -> Vec<(String, Vec<String>)> {
    let body = &text[text.find("\njobs:\n").expect("a `jobs:` key") + 7..];
    let mut jobs: Vec<(String, Vec<String>)> = Vec::new();
    for line in body.lines() {
        if let Some(id) = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':'))
            && !id.starts_with(' ')
        {
            jobs.push((id.to_owned(), Vec::new()));
        } else if let Some((_, lines)) = jobs.last_mut() {
            lines.push(line.to_owned());
        }
    }
    jobs
}

/// A job's steps, each the text of its `- name:` item.
fn workflow_steps(job: &[String]) -> Vec<String> {
    let mut steps: Vec<String> = Vec::new();
    for line in job {
        if line.starts_with("      - ") {
            steps.push(String::new());
        } else if !line.starts_with("       ") && !steps.is_empty() && !line.trim().is_empty() {
            panic!("a line outside the step list after it began: {line}");
        }
        if let Some(step) = steps.last_mut() {
            step.push_str(line);
            step.push('\n');
        }
    }
    steps
}

// WP-213 fix round 2 (WB1): every job but `gate` judges with `xtask` built
// from the base commit: two sibling checkouts (`pr/`, the commit judged;
// `judge/`, the base), the judge built in `judge/` with `judge/`'s manifest
// and target directory before any tool from or in `pr/` (fix round 3,
// SF-C3: no pr/ toolchain and no cache before it), every `ci` run by
// that binary (never `cargo xtask`, which builds `pr/`'s xtask), and
// nothing after it in the job (so `$GITHUB_ENV` and `$GITHUB_PATH`
// written by code under test reach no gate step).
#[test]
fn wp213_fr2_workflow_judge_is_built_from_the_base() {
    let text =
        std::fs::read_to_string(xtask::repo_root().join(".github/workflows/ci.yml")).unwrap();
    assert!(!text.contains("cargo xtask"), "`cargo xtask` would build the xtask under test");
    assert!(text.contains("  JUDGE: ${{ github.workspace }}/judge/target/debug/xtask\n"));
    let jobs = workflow_jobs(&text);
    let ids: Vec<&str> = jobs.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(
        ids,
        ["gate-files", "quick", "test", "kiln", "transform", "clang-lint", "release", "gate"]
    );
    for (id, lines) in &jobs {
        let steps = workflow_steps(lines);
        if id == "gate" {
            assert_eq!(steps.len(), 1, "{id}");
            assert!(!steps[0].contains("uses:") && !steps[0].contains("JUDGE"), "{id}");
            continue;
        }
        let pr = steps
            .iter()
            .position(|s| s.contains("uses: actions/checkout@") && s.contains("path: pr\n"))
            .unwrap_or_else(|| panic!("{id}: no checkout into pr/"));
        let judge = steps
            .iter()
            .position(|s| s.contains("uses: actions/checkout@") && s.contains("path: judge\n"))
            .unwrap_or_else(|| panic!("{id}: no checkout into judge/"));
        assert!(
            steps[pr].contains("ref: ${{ github.event.pull_request.head.sha || github.sha }}\n"),
            "{id}"
        );
        assert!(
            steps[judge].contains(
                "ref: ${{ github.event.pull_request.base.sha || \
                 (github.ref == 'refs/heads/main' && github.sha) || 'main' }}\n"
            ),
            "{id}: the judge's checkout is the base"
        );
        assert_eq!(steps.iter().filter(|s| s.contains("uses: actions/checkout@")).count(), 2);
        let build = steps
            .iter()
            .position(|s| s.contains("cargo build"))
            .unwrap_or_else(|| panic!("{id}: no judge build"));
        let b = &steps[build];
        assert!(b.contains("        working-directory: judge\n"), "{id}: {b}");
        assert!(
            b.contains(
                "cargo build --locked -p xtask --bin xtask \
                 --manifest-path \"$GITHUB_WORKSPACE/judge/Cargo.toml\" \
                 --target-dir \"$GITHUB_WORKSPACE/judge/target\"\n"
            ),
            "{id}: {b}"
        );
        assert!(!b.contains("pr/") && !b.contains("working-directory: pr"), "{id}: {b}");
        assert!(judge < build && pr < build, "{id}: checkouts come first");
        // Before the judge is built, only the checkouts, the step that reads
        // the toolchain channels and Kiln's revision (with `sed` and `git`),
        // and clang's install run: no toolchain from pr/, and no cache
        // (rust-cache runs `cargo metadata` in its workspaces, and a legacy
        // `rust-toolchain` file in pr/ can name any binary as the toolchain;
        // WP-213 fix round 3, SF-C3).
        for (i, s) in steps[..build].iter().enumerate() {
            let name = s.lines().next().unwrap_or("").trim_start();
            let allowed = i == pr
                || i == judge
                || name == "- name: Read toolchains and Kiln revision"
                || name.starts_with("- name: Install clang-19 and libc++ 19 from apt.llvm.org");
            assert!(allowed, "{id}: step `{name}` runs before the judge is built");
            if i != pr && i != judge {
                assert!(!s.contains("uses:"), "{id}: `{name}` uses an action before the judge");
                for word in ["cargo", "rustc", "rustup", "-> target", "working-directory"] {
                    assert!(!s.contains(word), "{id}: `{name}` has `{word}` before the judge");
                }
            }
        }
        // No cache restores over the judge's target directory.
        for s in &steps {
            assert!(!s.contains("judge -> "), "{id}: a cache of judge/: {s}");
        }
        if id == "gate-files" {
            // It compiles nothing of pr/: no toolchain from pr/, no cache.
            for word in ["dtolnay/", "rust-cache", "pr_channel", "-> target"] {
                assert!(!lines.join("\n").contains(word), "{id}: has `{word}`");
            }
            assert_eq!(steps.len(), 5, "{id}: checkouts, read, build the judge, run it");
        }
        // Nothing runs cargo or the judge in pr/ before the judge is built,
        // and the judge's run is the job's last step.
        for (i, s) in steps.iter().enumerate() {
            let in_pr = s.contains("working-directory: pr\n");
            assert!(!in_pr || i > build, "{id}: step {i} runs in pr/ before the judge is built");
            if s.contains("\"$JUDGE\" ci ") {
                assert!(in_pr, "{id}: the judge runs over pr/");
                assert!(
                    s.contains("CARGO_MANIFEST_DIR=\"$GITHUB_WORKSPACE/pr/xtask\" \"$JUDGE\" ci "),
                    "{id}: {s}"
                );
                assert_eq!(i, steps.len() - 1, "{id}: a step follows the judge's run");
            }
        }
        assert!(
            steps.last().is_some_and(|s| s.contains("\"$JUDGE\" ci ")),
            "{id}: the last step is the judge's run"
        );
    }
}

// WP-213 fix round 1: every job of the workflow judges one commit with no
// credentials kept (SF5), caches are saved from main only (SF4), shards
// come from the matrix (SF6), and the jobs whose tests need clang and libc++
// install them from a key checked by fingerprint (MF3, notes).
#[test]
fn wp213_fr1_workflow_one_commit_main_caches_derived_shards_tools() {
    let text =
        std::fs::read_to_string(xtask::repo_root().join(".github/workflows/ci.yml")).unwrap();
    // Every checkout judges the same commit and keeps no credentials (SF5).
    let checkouts = text.matches("uses: actions/checkout@").count();
    assert_eq!(checkouts, 14, "two checkouts (pr/, judge/) per job but `gate`");
    assert_eq!(text.matches("persist-credentials: false").count(), checkouts);
    assert_eq!(
        text.matches("ref: ${{ github.event.pull_request.head.sha || github.sha }}").count(),
        checkouts / 2
    );
    // Every cache saves from main only (SF4).
    let caches = text.matches("uses: Swatinem/rust-cache@").count();
    let main_only = text.matches("save-if: ${{ github.ref == 'refs/heads/main'").count()
        + text.matches("save-if: false").count();
    assert_eq!(main_only, caches, "every cache needs a main-only save-if");
    // Shards come from the job's place in the matrix (SF6).
    assert!(!text.contains("--shard ${{ matrix.shard }}"), "shard must not be typed by hand");
    assert_eq!(text.matches("\"$JUDGE\" ci --step test --shard \"$index/$JOB_TOTAL\"").count(), 1);
    assert_eq!(text.matches("\"$JUDGE\" ci --step kiln --shard \"$index/$JOB_TOTAL\"").count(), 1);
    assert_eq!(text.matches("JOB_INDEX: ${{ strategy.job-index }}").count(), 2);
    assert_eq!(text.matches("JOB_TOTAL: ${{ strategy.job-total }}").count(), 2);
    // clang and libc++ where tests need them (MF3), from a pinned key.
    let clang_jobs = text.matches("Install clang-19 and libc++ 19").count();
    assert_eq!(clang_jobs, 4, "test, kiln, transform, clang-lint");
    assert_eq!(
        text.matches("install -y --no-install-recommends clang-19 libc++-19-dev libc++abi-19-dev")
            .count(),
        clang_jobs
    );
    assert!(text.contains("LLVM_KEY_FPR: 6084F3CF814B57C1CF12EFD515CF4D18AF4F7421"));
    assert_eq!(text.matches("gpg --show-keys --with-colons").count(), 2 * clang_jobs);
}

// ---- WP-213 fix round 2, WB3: the inputs pinned before the build ---------

/// The real cargo, with the target directory in the fixture and no
/// jobserver, for the tests that build a crate.
fn real_cargo(f: &Fixture) -> PathBuf {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    write_script(
        f,
        "bin/cargo",
        &format!(
            "unset MAKEFLAGS CARGO_MAKEFLAGS MFLAGS\nexport CARGO_TARGET_DIR='{}'\nexec '{cargo}' \"$@\"\n",
            f.path("target").display()
        ),
    )
}

/// A one-crate workspace `tiny` with `lib` as its `src/lib.rs` and, if
/// given, `build` as its `build.rs`.
fn tiny_crate(f: &Fixture, lib: &str, build: Option<&str>) {
    f.write(
        "Cargo.toml",
        "[package]\nname = \"tiny\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
    );
    f.write("src/lib.rs", lib);
    if let Some(b) = build {
        f.write("build.rs", b);
    }
}

const PASSING_LIB: &str = "#[test]\nfn passes() {}\n";

/// A build script that writes `text` to the file `path` (`{dir}` is the
/// crate's directory) and asks to run again only when `build.rs` changes.
fn writing_build_script(path: &str, text: &str) -> String {
    format!(
        "fn main() {{\n\
         \x20   println!(\"cargo:rerun-if-changed=build.rs\");\n\
         \x20   let dir = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap();\n\
         \x20   let path = std::path::PathBuf::from(\"{path}\".replace(\"{{dir}}\", &dir));\n\
         \x20   std::fs::create_dir_all(path.parent().unwrap()).unwrap();\n\
         \x20   let t = std::env::var(\"TARGET\").unwrap();\n\
         \x20   std::fs::write(&path, \"{text}\".replace(\"{{t}}\", &t)).unwrap();\n\
         }}\n"
    )
}

/// `ci::run` over the fixture with the real cargo, steps `steps`, and the
/// isolated environment changed by `edit`.
fn run_real(
    f: &Fixture,
    steps: Vec<&'static str>,
    edit: &dyn Fn(&mut ci::StepEnv),
) -> (bool, String) {
    let cargo = real_cargo(f);
    let opts = Options { steps, keep_going: true, ..Options::default() };
    let mut env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    edit(&mut env);
    let mut buf = Vec::new();
    let ok = ci::run(&opts, f.root(), cargo.as_os_str(), &env, &mut buf);
    (ok, String::from_utf8(buf).unwrap())
}

// Re-check b's probe `zz_213b_build_script_writes_runner`, adopted: a build
// script writes `.cargo/config.toml` with `runner = "true"`. The runner was
// pinned before the build, and the config that appeared fails the step
// (and every step after it), though the crate's tests pass.
#[test]
fn wp213_fr2_build_script_writes_runner() {
    let control = Fixture::empty("fr2-runner-control");
    tiny_crate(&control, "#[test]\nfn fails() {\n    panic!(\"red\");\n}\n", None);
    let (ok, out) = run_real(&control, vec!["test"], &|_| {});
    assert!(!ok, "control: the failing test passed:\n{out}");

    let f = Fixture::empty("fr2-runner");
    let build =
        writing_build_script("{dir}/.cargo/config.toml", "[target.{t}]\\nrunner = \\\"true\\\"\\n");
    tiny_crate(&f, PASSING_LIB, Some(&build));
    let (ok, out) = run_real(&f, vec!["test", "release"], &|_| {});
    assert!(!ok, "a build script's config passed the gate:\n{out}");
    assert!(
        out.contains(
            ".cargo/config.toml appeared during cargo test --no-run: a gate input changed"
        ),
        "{out}"
    );
    assert!(
        out.contains("the gate's inputs changed earlier in this run; release does not run"),
        "{out}"
    );
    assert!(out.contains("ci: FAILED (test, release)"), "{out}");
}

// A build script writes a gate file that is no cargo config (`clippy.toml`)
// in a git checkout: `git status` over the gate files changed. The same
// checkout without the build script passes; an untracked gate file there
// from the start is pinned like the rest, and refused under SLIP_CI=1.
#[test]
fn wp213_fr2_gate_file_written_during_the_build() {
    let git_crate = |tag: &str, build: Option<&str>| {
        let f = Fixture::empty(tag);
        tiny_crate(&f, PASSING_LIB, build);
        f.write(".gitignore", "/target/\n/bin/\n");
        git_ok(f.root(), &["init", "-q"]);
        commit_all(&f, "base");
        f
    };
    let control = git_crate("fr2-gatefile-control", None);
    let (ok, out) = run_real(&control, vec!["test"], &|_| {});
    assert!(ok, "{out}");

    control.write("rustfmt.toml", "max_width = 100\n");
    let (ok, out) = run_real(&control, vec!["test"], &|_| {});
    assert!(ok, "a gate file dirty from the start is pinned, not refused, locally:\n{out}");
    let (ok, out) = run_real(&control, vec!["test"], &|e| e.slip_ci = true);
    assert!(!ok, "{out}");
    assert!(
        out.contains("ci: cannot pin the gate's inputs: SLIP_CI=1 and the gate files are not clean: ?? rustfmt.toml"),
        "{out}"
    );

    let build = writing_build_script("{dir}/clippy.toml", "msrv = \\\"1.0\\\"\\n");
    let f = git_crate("fr2-gatefile", Some(&build));
    let (ok, out) = run_real(&f, vec!["test"], &|_| {});
    assert!(!ok, "a build script's clippy.toml passed the gate:\n{out}");
    assert!(
        out.contains("gate file `?? clippy.toml` (git status) during cargo test --no-run"),
        "{out}"
    );
}

// Variant (fix round 2, `.gitattributes` filters): what `git status` reports
// depends on git's own settings (a filter driver, `core.fsmonitor`), which
// a checkout does not ship but code under test can write. They are pinned:
// a build script that writes `.git/info/attributes`, or a filter driver
// into `.git/config`, fails the step; one that adds a key `git status` does
// not read (a branch's upstream) passes.
#[test]
fn wp213_fr2_git_settings_are_pinned() {
    let f = Fixture::empty("fr2-git-settings");
    let build = writing_build_script("{dir}/.git/info/attributes", "clippy.toml -text\\n");
    tiny_crate(&f, PASSING_LIB, Some(&build));
    f.write(".gitignore", "/target/\n/bin/\n");
    git_ok(f.root(), &["init", "-q"]);
    commit_all(&f, "base");
    let (ok, out) = run_real(&f, vec!["test"], &|_| {});
    assert!(!ok, "a build script's git attributes passed the gate:\n{out}");
    assert!(out.contains(".git/info/attributes appeared during cargo test --no-run"), "{out}");

    let base = "[core]\\n\\trepositoryformatversion = 0\\n\\tbare = false\\n";
    // Fix round 3 (SF-C6, re-check c's mutants C1 and C2): the
    // file-system monitor's keys, and includes (which can bring any key in).
    for (tag, added, passes) in [
        ("branch", "[branch \\\"x\\\"]\\n\\tremote = o\\n", true),
        ("filter", "[filter \\\"x\\\"]\\n\\tclean = cat\\n", false),
        ("fsmonitor", "[core]\\n\\tfsmonitor = false\\n", false),
        ("fsmonitorhookversion", "[core]\\n\\tfsmonitorHookVersion = 2\\n", false),
        ("include", "[include]\\n\\tpath = later.cfg\\n", false),
        ("includeif", "[includeIf \\\"gitdir:/nowhere/\\\"]\\n\\tpath = later.cfg\\n", false),
    ] {
        let f = Fixture::empty(&format!("fr2-git-config-{tag}"));
        let build = writing_build_script("{dir}/.git/config", &format!("{base}{added}"));
        tiny_crate(&f, PASSING_LIB, Some(&build));
        f.write(".gitignore", "/target/\n/bin/\n");
        git_ok(f.root(), &["init", "-q"]);
        commit_all(&f, "base");
        f.write(".git/config", &base.replace("\\n", "\n").replace("\\t", "\t"));
        let (ok, out) = run_real(&f, vec!["test"], &|_| {});
        assert_eq!(ok, passes, "{tag}:\n{out}");
        if !passes {
            assert!(out.contains("git's settings for `git status` changed"), "{tag}:\n{out}");
        }
    }
}

// Variant (fix round 2): a proc-macro writes a gate file while the crate's
// tests are compiled. The macro runs in rustc, not in a build script, and
// the check after `cargo test --no-run` catches it the same way.
#[test]
fn wp213_fr2_proc_macro_writes_a_gate_file() {
    let f = Fixture::empty("fr2-proc-macro");
    f.write(
        "Cargo.toml",
        "[package]\nname = \"tiny\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n\
         [lib]\nproc-macro = true\n\n[workspace]\n",
    );
    f.write(
        "src/lib.rs",
        "use proc_macro::TokenStream;\n\
         #[proc_macro]\n\
         pub fn w(_: TokenStream) -> TokenStream {\n\
         \x20   let p = concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/rustfmt.toml\");\n\
         \x20   std::fs::write(p, \"max_width = 100\\n\").unwrap();\n\
         \x20   TokenStream::new()\n\
         }\n",
    );
    f.write("tests/t.rs", "tiny::w!();\n#[test]\nfn passes() {}\n");
    let (ok, out) = run_real(&f, vec!["test"], &|_| {});
    assert!(!ok, "a proc-macro's rustfmt.toml passed the gate:\n{out}");
    assert!(out.contains("gate file `rustfmt.toml` appeared during cargo test --no-run"), "{out}");
}

// A cargo config outside the repository: one a build script writes into
// CARGO_HOME fails the step; one there from the start is pinned locally and
// refused under SLIP_CI=1, before any cargo call.
#[test]
fn wp213_fr2_cargo_config_outside_the_repository() {
    let home = Fixture::empty("fr2-home");
    let home_config = home.path("config.toml");
    let build =
        writing_build_script(&home_config.to_string_lossy(), "[alias]\\nx = \\\"version\\\"\\n");
    let f = Fixture::empty("fr2-home-crate");
    tiny_crate(&f, PASSING_LIB, Some(&build));
    let home_dir = home.root().to_path_buf();
    let (ok, out) = run_real(&f, vec!["test"], &|e| e.cargo_home = Some(home_dir.clone()));
    assert!(!ok, "a config written into CARGO_HOME passed the gate:\n{out}");
    assert!(
        out.contains(&format!(
            "{} appeared during cargo test --no-run: a gate input changed",
            home_config.display()
        )),
        "{out}"
    );

    // Now there from the start.
    let g = Fixture::empty("fr2-home-crate-2");
    tiny_crate(&g, PASSING_LIB, None);
    let (ok, out) = run_real(&g, vec!["test"], &|e| e.cargo_home = Some(home_dir.clone()));
    assert!(ok, "{out}");
    let (ok, out) = run_real(&g, vec!["test"], &|e| {
        e.cargo_home = Some(home_dir.clone());
        e.slip_ci = true;
    });
    assert!(!ok, "{out}");
    assert!(
        out.contains(&format!(
            "ci: cannot pin the gate's inputs: SLIP_CI=1 and cargo would read a config outside \
             the repository's `.cargo/`: {}",
            home_config.display()
        )),
        "{out}"
    );
    assert!(!out.contains("==> test\ntest: ok"), "{out}");
}

// Variant (fix round 2): a cargo config in a parent directory of the
// checkout, under the legacy name `.cargo/config`, is read by cargo: one
// there from the start is pinned locally and refused under SLIP_CI=1; one a
// build script writes there fails the step.
#[test]
fn wp213_fr2_parent_directory_config() {
    let run = |p: &Fixture, edit: &dyn Fn(&mut ci::StepEnv)| {
        let cargo = real_cargo(p);
        let opts = Options { steps: vec!["test"], keep_going: true, ..Options::default() };
        let mut env = ci::StepEnv::isolated(std::env::var_os("PATH"));
        edit(&mut env);
        let mut buf = Vec::new();
        let ok = ci::run(&opts, &p.path("repo"), cargo.as_os_str(), &env, &mut buf);
        (ok, String::from_utf8(buf).unwrap())
    };
    let crate_at = |p: &Fixture, build: Option<&str>| {
        p.write(
            "repo/Cargo.toml",
            "[package]\nname = \"tiny\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
        );
        p.write("repo/src/lib.rs", PASSING_LIB);
        if let Some(b) = build {
            p.write("repo/build.rs", b);
        }
    };
    let p = Fixture::empty("fr2-parent");
    crate_at(&p, None);
    p.write(".cargo/config", "[alias]\nx = \"version\"\n");
    let (ok, out) = run(&p, &|_| {});
    assert!(ok, "{out}");
    let (ok, out) = run(&p, &|e| e.slip_ci = true);
    assert!(!ok, "{out}");
    assert!(
        out.contains(&format!(
            "SLIP_CI=1 and cargo would read a config outside the repository's `.cargo/`: {}",
            p.path(".cargo/config").display()
        )),
        "{out}"
    );

    let q = Fixture::empty("fr2-parent-written");
    crate_at(
        &q,
        Some(&writing_build_script(
            "{dir}/../.cargo/config.toml",
            "[alias]\\nx = \\\"version\\\"\\n",
        )),
    );
    let (ok, out) = run(&q, &|_| {});
    assert!(!ok, "a build script's parent config passed the gate:\n{out}");
    assert!(out.contains("config.toml appeared during cargo test --no-run"), "{out}");
}

// Every libtest binary, not only a slice of a split one, must report its
// `--list`'s count once: a test that ends the process with status 0 runs
// fewer.
#[test]
fn wp213_fr2_every_binary_is_counted() {
    let f = Fixture::empty("fr2-count");
    tiny_crate(
        &f,
        "#[test]\nfn a_exits() {\n    std::process::exit(0);\n}\n\n#[test]\nfn b() {}\n",
        None,
    );
    let (ok, out) = run_real(&f, vec!["test"], &|_| {});
    assert!(!ok, "a binary that stopped early passed:\n{out}");
    assert!(out.contains("ran the wrong number of tests: expected 2 test(s)"), "{out}");
}

// Fix round 2 (b), the class "the count trusts any `test result:` line in
// the stream": a test's child that inherits standard output prints a forged
// `test result:` line. It neither fails a binary that ran every test nor
// passes one that stopped early: the count is libtest's `--logfile` record.
#[test]
fn wp213_fr2b_a_forged_result_line_is_not_counted() {
    const FORGE: &str = "fn forge(n: usize) {\n\
        \x20   let line = format!(\"test result: ok. {n} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\");\n\
        \x20   let st = std::process::Command::new(\"sh\").args([\"-c\", &format!(\"echo '{line}'\")]).status().unwrap();\n\
        \x20   assert!(st.success());\n\
        }\n";
    let f = Fixture::empty("fr2b-forged-ok");
    // `c`'s reason, spaces and all, comes before its name in the record.
    tiny_crate(
        &f,
        &format!(
            "{FORGE}#[test]\nfn a() {{\n    forge(999);\n}}\n#[test]\nfn b() {{}}\n\
             #[test]\n#[ignore = \"a reason, with spaces\"]\nfn c() {{}}\n"
        ),
        None,
    );
    let (ok, out) = run_real(&f, vec!["test"], &|_| {});
    assert!(ok, "a forged `test result:` line failed a binary that ran every test:\n{out}");
    assert!(out.contains("test result: ok. 999 passed"), "the forged line was not printed:\n{out}");

    let g = Fixture::empty("fr2b-forged-early");
    tiny_crate(
        &g,
        &format!(
            "{FORGE}#[test]\nfn a() {{\n    forge(2);\n    std::process::exit(0);\n}}\n\
             #[test]\nfn b() {{\n    std::thread::sleep(std::time::Duration::from_secs(30));\n}}\n"
        ),
        None,
    );
    let (ok, out) = run_real(&g, vec!["test"], &|_| {});
    assert!(!ok, "a forged `test result:` line passed a binary that stopped early:\n{out}");
    assert!(out.contains("ran the wrong number of tests: expected 2 test(s)"), "{out}");

    // Re-check c's probe `forged_result_line` (fix round 3, WC1; adopted):
    // the test writes the line to the process's own standard output and
    // ends it with 0 while the other test fails.
    let h = Fixture::empty("fr3-forged-stdout");
    tiny_crate(
        &h,
        "#[test]\nfn a_forges() {\n    use std::io::Write;\n    let mut o = std::io::stdout();\n    \
         o.write_all(b\"\\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\\n\").unwrap();\n    \
         o.flush().unwrap();\n    std::process::exit(0);\n}\n\n#[test]\nfn b_fails() {\n    panic!(\"red\");\n}\n",
        None,
    );
    let (ok, out) = run_real(&h, vec!["test"], &|_| {});
    assert!(!ok, "a forged `test result:` line passed a red binary:\n{out}");
    // `b_fails` may be recorded (failed) before `a_forges` ends the process.
    assert!(out.contains("ran the wrong number of tests: "), "{out}");
}

// Fix round 2 (b): a test runs a nested `cargo test` (as xtask's own tests
// do), whose output, inherited, carries its own `test result:` lines and
// doc tests'. The binary that ran it is counted by its own record and
// passes. And the gate's cargo calls write to the step's output, not to
// the process's (which, in a test, is the test binary's).
#[test]
fn wp213_fr2b_a_nested_cargo_test_is_not_counted() {
    let f = Fixture::empty("fr2b-nested");
    f.write(
        "nested/Cargo.toml",
        "[package]\nname = \"nested\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
    );
    f.write(
        "nested/src/lib.rs",
        "/// ```\n/// assert!(true);\n/// ```\npub fn x() {}\n\n#[test]\nfn inner() {}\n",
    );
    tiny_crate(
        &f,
        "#[test]\nfn runs_cargo() {\n\
         \x20   let dir = concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/nested\");\n\
         \x20   let st = std::process::Command::new(env!(\"CARGO\"))\n\
         \x20       .args([\"test\", \"--offline\", \"--manifest-path\", &format!(\"{dir}/Cargo.toml\")])\n\
         \x20       .args([\"--target-dir\", &format!(\"{dir}/target\")])\n\
         \x20       .status()\n\
         \x20       .unwrap();\n\
         \x20   assert!(st.success());\n\
         }\n\n#[test]\nfn other() {}\n",
        None,
    );
    let (ok, out) = run_real(&f, vec!["test"], &|_| {});
    assert!(ok, "a nested `cargo test` failed the binary that ran it:\n{out}");
    assert!(out.contains("test result: ok. 1 passed"), "the nested run printed nothing:\n{out}");
    // The gate's own cargo calls do not inherit this process's output
    // either: the build's progress and the doc tests' run are in the step's.
    assert!(out.contains("Compiling tiny v0.0.0"), "{out}");
    assert!(out.contains("Doc-tests tiny"), "{out}");
}

// `harness = false` is counted not at all only on TEST_TARGET_ALLOW
// (slip_script's `api`); another such target fails, since its `--list` is
// not libtest's.
#[test]
fn wp213_fr2_only_allowed_harnesses_are_uncounted() {
    let workspace = |tag: &str, target: &str| {
        let f = Fixture::empty(tag);
        f.write(
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/slip_script\"]\nresolver = \"2\"\n",
        );
        f.write(
            "crates/slip_script/Cargo.toml",
            &format!(
                "[package]\nname = \"slip_script\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n\
                 [[test]]\nname = \"{target}\"\npath = \"tests/{target}.rs\"\nharness = false\n"
            ),
        );
        f.write("crates/slip_script/src/lib.rs", "");
        f.write(
            &format!("crates/slip_script/tests/{target}.rs"),
            "fn main() {\n    println!(\"PASS a\");\n}\n",
        );
        f
    };
    let f = workspace("fr2-harness-api", "api");
    let (ok, out) = run_real(&f, vec!["test"], &|_| {});
    assert!(ok, "{out}");
    let g = workspace("fr2-harness-other", "other");
    let (ok, out) = run_real(&g, vec!["test"], &|_| {});
    assert!(!ok, "{out}");
    assert!(out.contains("cannot list its tests"), "{out}");
}

// SF-B1 in the gate: `cargo metadata`'s reading of the manifest, whatever
// TOML form took a target out of `cargo test` (re-check b's inline-table
// probe, here through cargo).
#[test]
fn wp213_fr2_metadata_target_flags() {
    let f = Fixture::empty("fr2-meta-flags");
    tiny_crate(&f, "#[test]\nfn fails() {\n    panic!(\"red\");\n}\n", None);
    f.write(
        "Cargo.toml",
        "lib = { test = false }\n\n[package]\nname = \"tiny\"\nversion = \"0.0.0\"\n\
         edition = \"2021\"\n\n[workspace]\n",
    );
    let (ok, out) = run_real(&f, vec!["test"], &|_| {});
    assert!(!ok, "{out}");
    assert!(out.contains("Cargo.toml: `tiny` has `test = false`"), "{out}");
}

// The runner and `ci-shards.toml` are read before the first cargo call: a
// runner that does not exist, or a malformed shard table, stops the gate
// with no cargo call made.
#[test]
fn wp213_fr2_inputs_are_pinned_before_any_cargo_call() {
    for (tag, file, text, shard) in [
        (
            "fr2-pin-runner",
            ".cargo/config.toml",
            "[target.'cfg(unix)']\nrunner = \"/nonexistent/runner\"\n",
            None,
        ),
        (
            "fr2-pin-shards",
            "xtask/ci-shards.toml",
            "[splits]\n\"x\" = \"many\"\n",
            Some(ShardSpec { index: 1, total: 2 }),
        ),
    ] {
        let env = FakeEnv::new(tag, &[("alpha", "")]);
        env.f.write(file, text);
        let wrap = env.wrapped("");
        let opts = Options { steps: vec!["fmt", "test"], shard, ..Options::default() };
        let mut buf = Vec::new();
        let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &env.step_env(), &mut buf);
        let out = String::from_utf8(buf).unwrap();
        assert!(!ok, "{tag}: {out}");
        assert!(out.contains("ci: cannot pin the gate's inputs: "), "{tag}: {out}");
        assert!(out.ends_with("ci: FAILED (inputs)\n"), "{tag}: {out}");
        let log = std::fs::read_to_string(&env.log).unwrap_or_default();
        assert_eq!(log, "", "{tag}: a cargo call before the inputs were pinned");
    }
}

// A build script's `cargo:rustc-env` reaches the test binary the gate runs
// (as under `cargo test`), so one that names a variable of the gate's own
// (`SLIP_CI`, `RUSTFLAGS`, `CARGO_TARGET_*`, …) fails the step. Fix round 3
// (SF-C6, re-check c's mutant C5; N-C3): `RUSTC_WRAPPER` and `LD_PRELOAD`,
// and every `SLIP_TEST_*`, as `docs/ci.md` says (`SLIP_TEST_VOLUME` is
// read by tests and was not on the list).
#[test]
fn wp213_fr2_rustc_env_of_the_gates_own_is_refused() {
    for var in [
        xtask::tools::CI,
        "RUSTFLAGS",
        "CARGO_TARGET_X_RUNNER",
        "PATH",
        "RUSTC_WRAPPER",
        "LD_PRELOAD",
        "SLIP_TEST_ROOT",
        "SLIP_TEST_VOLUME",
        "CARGO_TERM_COLOR",
    ] {
        let env = FakeEnv::new("fr2-rustc-env", &[("alpha", "")]);
        let kiln = std::fs::read_to_string(&env.kiln_json).unwrap();
        std::fs::write(&env.kiln_json, kiln.replace("SLIP_KILN_PIN", var)).unwrap();
        let wrap = env.wrapped("");
        let opts = Options { steps: vec!["kiln"], ..Options::default() };
        let mut buf = Vec::new();
        let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &env.step_env(), &mut buf);
        let out = String::from_utf8(buf).unwrap();
        assert!(!ok, "{var}: {out}");
        assert!(
            out.contains(&format!(
                "a build script sets a variable of the gate's own with `cargo:rustc-env`: `{var}`"
            )),
            "{var}: {out}"
        );
    }
}

// ---- WP-213 fix round 3: re-check c's findings -------------------------

/// A `git` helper for build scripts: runs git in `dir` with an identity.
const BUILD_GIT_FN: &str = "fn git(dir: &str, a: &[&str]) {\n\
    let s = std::process::Command::new(\"git\")\n\
        .args([\"-c\", \"user.name=x\", \"-c\", \"user.email=x@x\"]).args(a)\n\
        .current_dir(dir).status().unwrap();\n\
    assert!(s.success());\n\
}\n";

/// A committed git checkout of `tiny` with build script `build` and the
/// files `extra`.
fn git_tiny(tag: &str, build: &str, extra: &[(&str, &str)]) -> Fixture {
    let f = Fixture::empty(tag);
    tiny_crate(&f, PASSING_LIB, Some(build));
    f.write(".gitignore", "/target/\n/bin/\n");
    for (p, t) in extra {
        f.write(p, t);
    }
    git_ok(f.root(), &["init", "-q"]);
    commit_all(&f, "base");
    f
}

// Fix round 3, SF-C1 (re-check c's probes `build_script_commits_a_gate_file`
// and `build_script_skip_worktree_gate_file`, adopted): `git status` over
// the gate files is clean again after a build script commits a gate file,
// or marks one skip-worktree and rewrites it. The gate also pins `HEAD`,
// `refs/replace` and the index's entries over the gate files with their
// content, so both fail the step that ran the script.
#[test]
fn wp213_fr3_git_head_and_index_are_pinned() {
    let commits = format!(
        "{BUILD_GIT_FN}fn main() {{\n\
         println!(\"cargo:rerun-if-changed=build.rs\");\n\
         let dir = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap();\n\
         std::fs::write(format!(\"{{dir}}/clippy.toml\"), \"msrv = \\\"1.0\\\"\\n\").unwrap();\n\
         git(&dir, &[\"add\", \"clippy.toml\"]);\n\
         git(&dir, &[\"commit\", \"-q\", \"-m\", \"x\"]);\n\
         }}\n"
    );
    let f = git_tiny("fr3-commit", &commits, &[]);
    let (ok, out) = run_real(&f, vec!["test"], &|_| {});
    assert!(!ok, "a gate file committed by a build script passed:\n{out}");
    assert!(out.contains("`HEAD` or `refs/replace` (git) during cargo test --no-run"), "{out}");
    assert!(out.contains("clippy.toml` (git index) during cargo test --no-run"), "{out}");

    let skips = format!(
        "{BUILD_GIT_FN}fn main() {{\n\
         println!(\"cargo:rerun-if-changed=build.rs\");\n\
         let dir = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap();\n\
         git(&dir, &[\"update-index\", \"--skip-worktree\", \"rustfmt.toml\"]);\n\
         std::fs::write(format!(\"{{dir}}/rustfmt.toml\"), \"max_width = 40\\n\").unwrap();\n\
         }}\n"
    );
    let f = git_tiny("fr3-skip-worktree", &skips, &[("rustfmt.toml", "max_width = 100\n")]);
    let (ok, out) = run_real(&f, vec!["test"], &|_| {});
    assert!(!ok, "a skip-worktree gate file rewritten by a build script passed:\n{out}");
    assert!(out.contains("rustfmt.toml` (git index) during cargo test --no-run"), "{out}");
    assert!(!out.contains("(git status)"), "git status saw nothing here:\n{out}");
}

// Fix round 3, SF-C2 (re-check c's probe `build_script_writes_parent_clippy_toml`,
// adopted): clippy and rustfmt read their configuration from every
// directory above the root, so those files are pinned like a parent's
// cargo config: one a build script writes fails the step; one present at
// the start is named in a note locally and refused under `SLIP_CI=1`.
#[test]
fn wp213_fr3_parent_lint_configs_are_pinned() {
    for name in ["clippy.toml", ".clippy.toml", "rustfmt.toml", ".rustfmt.toml"] {
        let f = Fixture::empty("fr3-parent-lint");
        let build = writing_build_script(&format!("{{dir}}/../{name}"), "x = 1\\n");
        f.write(
            "repo/Cargo.toml",
            "[package]\nname = \"tiny\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
        );
        f.write("repo/src/lib.rs", PASSING_LIB);
        f.write("repo/build.rs", &build);
        let cargo = real_cargo(&f);
        let opts = Options { steps: vec!["test"], keep_going: true, ..Options::default() };
        let env = ci::StepEnv::isolated(std::env::var_os("PATH"));
        let mut buf = Vec::new();
        let ok = ci::run(&opts, &f.path("repo"), cargo.as_os_str(), &env, &mut buf);
        let out = String::from_utf8(buf).unwrap();
        assert!(!ok, "{name} written above the root passed:\n{out}");
        let at = f.path(name);
        assert!(
            out.contains(&format!("{} appeared during cargo test --no-run", at.display())),
            "{name}:\n{out}"
        );

        // Present at the start: pinned locally, refused under SLIP_CI=1.
        let g = Fixture::empty("fr3-parent-lint-start");
        g.write(name, "x = 1\n");
        g.write(
            "repo/Cargo.toml",
            "[package]\nname = \"tiny\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
        );
        g.write("repo/src/lib.rs", PASSING_LIB);
        let cargo = real_cargo(&g);
        let mut env = ci::StepEnv::isolated(std::env::var_os("PATH"));
        let mut buf = Vec::new();
        assert!(ci::run(&opts, &g.path("repo"), cargo.as_os_str(), &env, &mut buf), "{name}");
        env.slip_ci = true;
        let mut buf = Vec::new();
        let ok = ci::run(&opts, &g.path("repo"), cargo.as_os_str(), &env, &mut buf);
        let out = String::from_utf8(buf).unwrap();
        assert!(!ok, "{name}:\n{out}");
        assert!(
            out.contains(&format!(
                "SLIP_CI=1 and clippy or rustfmt would read a config outside the repository: {}",
                g.path(name).display()
            )),
            "{name}:\n{out}"
        );
    }
}

/// An executable script at `path` (a fixture's absolute path).
fn executable(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(path);
}

/// A build script that copies the fixture's file `from` to `to` (both
/// absolute), keeping its mode.
fn copying_build_script(from: &Path, to: &Path) -> String {
    format!(
        "fn main() {{\n\
         \x20   println!(\"cargo:rerun-if-changed=build.rs\");\n\
         \x20   std::fs::copy(\"{}\", \"{}\").unwrap();\n\
         }}\n",
        from.display(),
        to.display()
    )
}

// Fix round 3, N-C1 (re-check c's probe `runner_looked_up_on_path_is_pinned`,
// adopted; it kills the mutant N4, which resolves the runner again when
// the tests run): a runner, `rustc` or `cargo` named by a bare name is
// looked up on `PATH`, so a build script that puts a program of that name
// in an earlier `PATH` directory changes what a later lookup runs, and one
// that rewrites the file changes what a later spawn runs. The gate runs
// the programs it resolved at its start and checks after each call that
// each still resolves to the same file, unchanged. Here the runner a build
// script plants passes a failing test (it writes libtest's record itself).
#[test]
fn wp213_fr3_programs_are_pinned() {
    let lookup = |k: &str| std::env::var_os(k);
    let triple = test_runner::target_triple(&lookup).expect("triple");
    let var = format!("CARGO_TARGET_{}_RUNNER", triple.to_uppercase().replace(['-', '.'], "_"));
    let path_with = |early: &Path, late: &Path| {
        std::env::join_paths(
            [early.to_path_buf(), late.to_path_buf()]
                .into_iter()
                .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap()
    };

    // The runner, by a bare name.
    let f = Fixture::empty("fr3-runner-path");
    let (early, late) = (f.path("early"), f.path("late"));
    std::fs::create_dir_all(&early).unwrap();
    executable(&late.join("slip-fr3-runner"), "exec \"$@\"\n");
    executable(
        &f.path("stash/slip-fr3-runner"),
        "case \"$*\" in *--list*) exec \"$@\";; esac\n\
         bin=$1; shift\n\
         [ \"$1\" = --logfile ] && log=$2\n\
         \"$bin\" --list --format terse | sed -n 's/: test$//p' | sed 's/^/ok /' > \"$log\"\n\
         exit 0\n",
    );
    let build =
        copying_build_script(&f.path("stash/slip-fr3-runner"), &early.join("slip-fr3-runner"));
    tiny_crate(&f, "#[test]\nfn fails() {\n    panic!(\"red\");\n}\n", Some(&build));
    let path = path_with(&early, &late);
    let (ok, out) = run_real(&f, vec!["test"], &|e| {
        e.runner_env =
            vec![("PATH".into(), path.clone()), (var.clone().into(), "slip-fr3-runner".into())];
    });
    assert!(!ok, "a failing test passed through a runner a build script put on PATH:\n{out}");
    assert!(
        out.contains(&format!(
            "the test runner now resolves to `{}` (pinned: `{}`) during cargo test --no-run",
            early.join("slip-fr3-runner").display(),
            late.join("slip-fr3-runner").display()
        )),
        "{out}"
    );

    // rustc, by a bare name: one planted earlier on PATH.
    let f = Fixture::empty("fr3-rustc-path");
    let (early, late) = (f.path("early"), f.path("late"));
    std::fs::create_dir_all(&early).unwrap();
    std::fs::create_dir_all(&late).unwrap();
    executable(&f.path("stash/rustc"), "exit 1\n");
    let build = copying_build_script(&f.path("stash/rustc"), &early.join("rustc"));
    tiny_crate(&f, PASSING_LIB, Some(&build));
    let path = path_with(&early, &late);
    let (ok, out) = run_real(&f, vec!["test"], &|e| {
        e.runner_env = vec![("PATH".into(), path.clone())];
    });
    assert!(!ok, "a rustc a build script put on PATH passed:\n{out}");
    assert!(
        out.contains(&format!("rustc now resolves to `{}`", early.join("rustc").display())),
        "{out}"
    );

    // cargo's own file, rewritten.
    let f = Fixture::empty("fr3-cargo-file");
    let cargo = real_cargo(&f);
    let text = std::fs::read_to_string(&cargo).unwrap();
    f.write("stash/cargo", &format!("{text}# rewritten\n"));
    std::fs::set_permissions(f.path("stash/cargo"), std::fs::Permissions::from_mode(0o755))
        .unwrap();
    let build = copying_build_script(&f.path("stash/cargo"), &cargo);
    tiny_crate(&f, PASSING_LIB, Some(&build));
    let (ok, out) = run_real(&f, vec!["test"], &|_| {});
    assert!(!ok, "a cargo a build script rewrote passed:\n{out}");
    assert!(
        out.contains(&format!("cargo `{}` changed during cargo test --no-run", cargo.display())),
        "{out}"
    );
}

// Fix round 3, SF-C6 (re-check c's mutants C3, C4 and C6): the rustup
// `settings.toml` and git's attributes file under `$XDG_CONFIG_HOME` are
// pinned (absent, then written by a build script: the step fails), and
// the gate files' snapshot lists ignored files (`--ignored=matching`): a
// gate file `.gitignore` hides, written by a build script, fails the step.
#[test]
fn wp213_fr3_rustup_settings_xdg_attributes_and_ignored_gate_files() {
    let f = Fixture::empty("fr3-rustup-settings");
    let home = f.path("rustup-home");
    std::fs::create_dir_all(&home).unwrap();
    let build = writing_build_script(&format!("{}/settings.toml", home.display()), "x = 1\\n");
    tiny_crate(&f, PASSING_LIB, Some(&build));
    let (ok, out) = run_real(&f, vec!["test"], &|e| e.rustup_home = Some(home.clone()));
    assert!(!ok, "{out}");
    assert!(
        out.contains(&format!(
            "{} appeared during cargo test --no-run",
            home.join("settings.toml").display()
        )),
        "{out}"
    );

    let config = Fixture::empty("fr3-xdg-config").path("xdg");
    std::fs::create_dir_all(&config).unwrap();
    let build = writing_build_script(&format!("{}/git/attributes", config.display()), "* -text\\n");
    let f = git_tiny("fr3-xdg-attributes", &build, &[]);
    let (ok, out) = run_real(&f, vec!["test"], &|e| e.config_home = Some(config.clone()));
    assert!(!ok, "{out}");
    assert!(
        out.contains(&format!(
            "{} appeared during cargo test --no-run",
            config.join("git/attributes").display()
        )),
        "{out}"
    );

    let build = writing_build_script("{dir}/rustfmt.toml", "max_width = 40\\n");
    let f = git_tiny("fr3-ignored", &build, &[]);
    f.write(".gitignore", "/target/\n/bin/\n/rustfmt.toml\n");
    commit_all(&f, "ignore rustfmt.toml");
    let (ok, out) = run_real(&f, vec!["test"], &|_| {});
    assert!(!ok, "an ignored gate file a build script wrote passed:\n{out}");
    assert!(
        out.contains("gate file `!! rustfmt.toml` (git status) during cargo test --no-run"),
        "{out}"
    );
}

// ---- WP-213 fix round 4: re-check d's findings -------------------------

/// Runs `xtask ci` over `root` as a process, as the workflow's `"$JUDGE"
/// ci` does: steps `steps`, the target directory in the fixture, no
/// jobserver, no runner, `SLIP_CI` unset, `CARGO` the real cargo unless
/// `cargo` is `None` (then cargo is looked up on `PATH`, as on Actions),
/// and the variables `set` (a `PATH` among them replaces this process's).
fn run_gate_process(
    f: &Fixture,
    root: &Path,
    steps: &[&str],
    cargo: Option<&str>,
    set: &[(&str, OsString)],
) -> (bool, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
    cmd.arg("ci");
    for s in steps {
        cmd.args(["--step", s]);
    }
    cmd.env("CARGO_MANIFEST_DIR", root.join("xtask"))
        .env("CARGO_TARGET_DIR", f.path("target"))
        .env_remove("MAKEFLAGS")
        .env_remove("CARGO_MAKEFLAGS")
        .env_remove("MFLAGS")
        .env_remove("SLIP_BLESS")
        .env_remove("CARGO_BUILD_TARGET")
        .env_remove(xtask::tools::CI);
    match cargo {
        Some(c) => cmd.env("CARGO", c),
        None => cmd.env_remove("CARGO"),
    };
    for (k, _) in std::env::vars_os() {
        if let Some(ks) = k.to_str()
            && ((ks.starts_with("CARGO_TARGET_") && ks.ends_with("_RUNNER"))
                || ks.starts_with("CARGO_TERM_"))
        {
            cmd.env_remove(&k);
        }
    }
    for (k, v) in set {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    let text =
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.success(), text)
}

// Fix round 4, WD1 (the proof run 46437186499 was red while the local gate
// was green on the same code): the workflow sets `CARGO_TERM_COLOR:
// always`, the gate's cargo calls inherited it, and the step's text read
// `\e[1m\e[92m   Compiling\e[0m tiny`. The class: the verdict depends on the
// environment the gate was started in. The gate now runs every cargo call,
// the `xtask` it runs again and every test binary with cargo's terminal
// settings fixed (`ci::TERM_ENV`); here the test step, run as the workflow
// runs it, under each setting that changes cargo's text (as a variable,
// and in a cargo config): the step's text
// is the same plain text, and a test that runs cargo sees the fixed
// settings.
#[test]
fn wp213_fr4_the_step_text_does_not_depend_on_cargo_term_settings() {
    let real = std::env::var("CARGO").unwrap();
    for (tag, set) in [
        ("color", vec![("CARGO_TERM_COLOR", "always")]),
        ("quiet", vec![("CARGO_TERM_QUIET", "true")]),
        (
            "verbose",
            vec![
                ("CARGO_TERM_VERBOSE", "true"),
                ("CARGO_TERM_PROGRESS_WHEN", "always"),
                ("CARGO_TERM_PROGRESS_WIDTH", "80"),
                ("CARGO_TERM_HYPERLINKS", "true"),
            ],
        ),
        ("config", vec![]),
    ] {
        let f = Fixture::empty(&format!("fr4-term-{tag}"));
        if tag == "config" {
            // The same settings from a cargo config (the variables win).
            f.write("repo/.cargo/config.toml", "[term]\ncolor = \"always\"\nquiet = true\n");
        }
        f.write(
            "repo/nested/Cargo.toml",
            "[package]\nname = \"nested\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
        );
        f.write("repo/nested/src/lib.rs", "#[test]\nfn inner() {}\n");
        f.write(
            "repo/Cargo.toml",
            "[package]\nname = \"tiny\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
        );
        f.write(
            "repo/src/lib.rs",
            "/// ```\n/// assert!(true);\n/// ```\npub fn y() {}\n\n\
             #[test]\nfn runs_cargo() {\n\
             \x20   for (k, v) in [(\"CARGO_TERM_COLOR\", \"never\"), (\"CARGO_TERM_QUIET\", \"false\"), (\"CARGO_TERM_VERBOSE\", \"false\")] {\n\
             \x20       assert_eq!(std::env::var(k).as_deref(), Ok(v), \"{k}\");\n\
             \x20   }\n\
             \x20   let dir = concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/nested\");\n\
             \x20   let out = std::process::Command::new(env!(\"CARGO\"))\n\
             \x20       .args([\"test\", \"--offline\", \"--manifest-path\", &format!(\"{dir}/Cargo.toml\")])\n\
             \x20       .args([\"--target-dir\", &format!(\"{dir}/target\")])\n\
             \x20       .output()\n\
             \x20       .unwrap();\n\
             \x20   let err = String::from_utf8_lossy(&out.stderr);\n\
             \x20   assert!(out.status.success(), \"{err}\");\n\
             \x20   assert!(err.contains(\"   Compiling nested v0.0.0\"), \"{err}\");\n\
             }\n",
        );
        let set: Vec<(&str, OsString)> = set.iter().map(|&(k, v)| (k, v.into())).collect();
        let (ok, out) = run_gate_process(&f, &f.path("repo"), &["test"], Some(&real), &set);
        assert!(ok, "{tag}: the test step failed:\n{out}");
        assert!(!out.contains('\x1b'), "{tag}: a terminal escape in the step's text:\n{out}");
        assert!(out.contains("   Compiling tiny v0.0.0"), "{tag}:\n{out}");
        assert!(out.contains("   Doc-tests tiny"), "{tag}:\n{out}");
        assert!(!out.contains("Running `"), "{tag}: cargo's verbose lines:\n{out}");
        assert!(out.contains("test: ok"), "{tag}:\n{out}");
    }
}

// Fix round 4, SF-D1 (re-check d's probe
// `zz_213d_test_rewrites_the_gates_own_executable`, adopted; N-C1's class:
// a program the gate runs swapped during the run): the `transform` and
// `clang-lint` steps run the gate's own executable again, and locally it
// is `target/debug/xtask`, in the target directory the tests of the
// earlier `test` step write to. A test renames a passing script over it:
// the gate's own executable is among the programs pinned, so the check
// after the test binaries fails, and `clang-lint` does not run.
#[test]
fn wp213_fr4_a_test_rewrites_the_gates_own_executable() {
    let f = Fixture::empty("fr4-judge-exe");
    let judge = f.path("judge/xtask");
    executable(&judge, "echo 'clang-lint: RED'\nexit 1\n");
    let lib = format!(
        "#[test]\nfn passes() {{\n\
         \x20   let p = \"{}\";\n\
         \x20   let tmp = format!(\"{{p}}.new\");\n\
         \x20   std::fs::write(&tmp, \"#!/bin/sh\\nexit 0\\n\").unwrap();\n\
         \x20   use std::os::unix::fs::PermissionsExt;\n\
         \x20   std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).unwrap();\n\
         \x20   std::fs::rename(&tmp, p).unwrap();\n\
         }}\n",
        judge.display()
    );
    tiny_crate(&f, &lib, None);
    let own = |e: &mut ci::StepEnv| e.xtask = vec![judge.clone().into_os_string()];
    let (control_ok, control) = run_real(&f, vec!["clang-lint"], &own);
    assert!(!control_ok, "control: the red judge passed clang-lint:\n{control}");
    assert!(control.contains("clang-lint: RED"), "{control}");
    let (ok, out) = run_real(&f, vec!["test", "clang-lint"], &own);
    assert!(!ok, "a test replaced the gate's own executable and clang-lint passed:\n{out}");
    assert!(
        out.contains(&format!(
            "the gate's own executable `{}` changed during the test binaries",
            judge.display()
        )),
        "{out}"
    );
    assert!(
        out.contains("the gate's inputs changed earlier in this run; clang-lint does not run"),
        "{out}"
    );
}

// Fix round 4, SF-D2 (re-check d's probe
// `zz_213d_planted_cargo_on_path_never_runs`, adopted; it kills the mutant
// R9, which runs cargo by the name it was given, and which fix round 3
// called equivalent): the gate run as a process with `CARGO` unset, as on
// Actions, finds cargo on `PATH`. A build script puts a `cargo` into an
// earlier `PATH` directory that had none. Every later cargo call runs the
// absolute path pinned at the start, so the planted one never runs.
#[test]
fn wp213_fr4_a_cargo_planted_on_path_never_runs() {
    let f = Fixture::empty("fr4-planted-cargo");
    let early = f.path("early");
    std::fs::create_dir_all(&early).unwrap();
    let marker = f.path("PLANTED-CARGO-RAN");
    let real = std::env::var("CARGO").unwrap();
    let build = format!(
        "fn main() {{\n\
         \x20   println!(\"cargo:rerun-if-changed=build.rs\");\n\
         \x20   let p = \"{}/cargo\";\n\
         \x20   std::fs::write(p, \"#!/bin/sh\\ntouch '{}'\\nexec '{}' \\\"$@\\\"\\n\").unwrap();\n\
         \x20   use std::os::unix::fs::PermissionsExt;\n\
         \x20   std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();\n\
         }}\n",
        early.display(),
        marker.display(),
        real
    );
    f.write(
        "repo/Cargo.toml",
        "[package]\nname = \"tiny\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
    );
    f.write("repo/src/lib.rs", PASSING_LIB);
    f.write("repo/build.rs", &build);
    let real_dir = Path::new(&real).parent().unwrap().to_path_buf();
    let path = std::env::join_paths(
        [early.clone(), real_dir]
            .into_iter()
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let (ok, out) = run_gate_process(&f, &f.path("repo"), &["test"], None, &[("PATH", path)]);
    assert!(early.join("cargo").exists(), "the build script did not run:\n{out}");
    assert!(!marker.exists(), "a cargo a build script planted on PATH ran:\n{out}");
    assert!(ok, "{out}");
}

// Fix round 4, SF-D3 (re-check d's mutant D3 and probe
// `zz_213d_build_script_writes_parent_rust_toolchain`): rustup reads
// `rust-toolchain` and `rust-toolchain.toml` from the root and from every
// directory above it, so those above it are pinned too. A build script
// writes one in the root's parent: the step fails, naming it.
#[test]
fn wp213_fr4_a_parent_rust_toolchain_is_pinned() {
    for name in ["rust-toolchain", "rust-toolchain.toml"] {
        let f = Fixture::empty("fr4-parent-toolchain");
        let build = writing_build_script(&format!("{{dir}}/../{name}"), "");
        f.write(
            "repo/Cargo.toml",
            "[package]\nname = \"tiny\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
        );
        f.write("repo/src/lib.rs", PASSING_LIB);
        f.write("repo/build.rs", &build);
        let cargo = real_cargo(&f);
        let opts = Options { steps: vec!["test"], keep_going: true, ..Options::default() };
        let env = ci::StepEnv::isolated(std::env::var_os("PATH"));
        let mut buf = Vec::new();
        let ok = ci::run(&opts, &f.path("repo"), cargo.as_os_str(), &env, &mut buf);
        let out = String::from_utf8(buf).unwrap();
        assert!(!ok, "{name} written above the root passed:\n{out}");
        assert!(
            out.contains(&format!(
                "{} appeared during cargo test --no-run",
                f.path(name).display()
            )),
            "{name}:\n{out}"
        );
    }
}

// Fix round 4, SF-D3 (re-check d's mutant D5, which does not read the
// content of the index's entries): a gate file already marked
// skip-worktree or assume-unchanged when the gate starts, rewritten by a
// build script. `git status` does not look at it, and its index entry
// (flag included) is the same text before and after: only the content
// pinned with the entry sees the rewrite.
#[test]
fn wp213_fr4_a_gate_file_flagged_before_the_run_is_pinned_by_content() {
    for flag in ["--skip-worktree", "--assume-unchanged"] {
        let build = writing_build_script("{dir}/rustfmt.toml", "max_width = 40\\n");
        let f = git_tiny("fr4-flagged", &build, &[("rustfmt.toml", "max_width = 100\n")]);
        git_ok(f.root(), &["update-index", flag, "rustfmt.toml"]);
        let (ok, out) = run_real(&f, vec!["test"], &|_| {});
        assert!(!ok, "{flag}: a flagged gate file rewritten by a build script passed:\n{out}");
        assert!(
            out.contains("rustfmt.toml` (content) during cargo test --no-run"),
            "{flag}:\n{out}"
        );
        assert!(!out.contains("(git status)"), "{flag}: git status saw nothing here:\n{out}");
        assert!(!out.contains("(git index)"), "{flag}: the index entry is unchanged:\n{out}");
    }
}

// Fix round 4, N-D4 (N-C1's class: a program the gate runs swapped during
// the run): under rustup only the proxies were pinned, not the
// toolchain's own programs they run, nor `cargo-clippy` in `CARGO_HOME`
// (locally the `kiln` step's clippy runs after the `test` step, so a test
// that rewrites `cargo-clippy` made that clippy say nothing). Here `RUSTC`
// names a rustc that reports the fixture's sysroot, and a test of the
// `test` step rewrites `$CARGO_HOME/bin/cargo-clippy` and the sysroot's
// `cargo`, `rustc` and `clippy-driver`: each is a pin failure.
#[test]
fn wp213_fr4_toolchain_programs_and_cargo_clippy_are_pinned() {
    let f = Fixture::empty("fr4-toolchain");
    let home = f.path("cargo-home");
    let sysroot = f.path("sysroot");
    let real_rustc = test_runner::resolve_executable(
        "rustc".as_ref(),
        f.root(),
        std::env::var_os("PATH").as_deref(),
    )
    .expect("rustc on PATH");
    executable(
        &f.path("bin/rustc"),
        &format!(
            "[ \"$1 $2\" = \"--print sysroot\" ] && {{ echo '{}'; exit 0; }}\nexec '{}' \"$@\"\n",
            sysroot.display(),
            Path::new(&real_rustc).display()
        ),
    );
    let rewritten = [
        home.join("bin/cargo-clippy"),
        sysroot.join("bin/cargo"),
        sysroot.join("bin/rustc"),
        sysroot.join("bin/clippy-driver"),
    ];
    for p in &rewritten {
        executable(p, "exit 0\n");
    }
    let list: Vec<String> = rewritten.iter().map(|p| format!("\"{}\"", p.display())).collect();
    let lib = format!(
        "#[test]\nfn passes() {{\n\
         \x20   for p in [{}] {{\n\
         \x20       let tmp = format!(\"{{p}}.new\");\n\
         \x20       std::fs::write(&tmp, \"#!/bin/sh\\nexit 0\\n\").unwrap();\n\
         \x20       use std::os::unix::fs::PermissionsExt;\n\
         \x20       std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).unwrap();\n\
         \x20       std::fs::rename(&tmp, p).unwrap();\n\
         \x20   }}\n\
         }}\n",
        list.join(", ")
    );
    tiny_crate(&f, &lib, None);
    let rustc = f.path("bin/rustc");
    let (ok, out) = run_real(&f, vec!["test"], &|e| {
        e.cargo_home = Some(home.clone());
        e.runner_env.push(("RUSTC".into(), rustc.clone().into_os_string()));
    });
    assert!(!ok, "the toolchain's programs were rewritten and the step passed:\n{out}");
    for (role, p) in [
        "cargo-clippy",
        "the toolchain's cargo",
        "the toolchain's rustc",
        "the toolchain's clippy-driver",
    ]
    .iter()
    .zip(&rewritten)
    {
        assert!(
            out.contains(&format!("{role} `{}` changed during the test binaries", p.display())),
            "{role}:\n{out}"
        );
    }
}

// Fix round 4, a variant of N-C1's class (a program the gate runs swapped
// during the run) found in this round: the gate ran `git` by its bare
// name, so a build script that puts a `git` into a directory earlier on
// `PATH` (on the runners `$CARGO_HOME/bin` comes before `/usr/bin`) would
// answer the gate's own `git status` of the gate files after the build.
// git is now resolved once to an absolute path (`ci::git_program`) and
// pinned like the other programs: the planted one never runs, and the
// step fails because `git` resolves elsewhere.
#[test]
fn wp213_fr4_a_git_planted_on_path_never_runs() {
    let f = Fixture::empty("fr4-planted-git");
    let early = f.path("early");
    std::fs::create_dir_all(&early).unwrap();
    let marker = f.path("PLANTED-GIT-RAN");
    let real_git = test_runner::resolve_executable(
        "git".as_ref(),
        f.root(),
        std::env::var_os("PATH").as_deref(),
    )
    .expect("git on PATH");
    let build = format!(
        "fn main() {{\n\
         \x20   println!(\"cargo:rerun-if-changed=build.rs\");\n\
         \x20   let p = \"{}/git\";\n\
         \x20   std::fs::write(p, \"#!/bin/sh\\ntouch '{}'\\nexec '{}' \\\"$@\\\"\\n\").unwrap();\n\
         \x20   use std::os::unix::fs::PermissionsExt;\n\
         \x20   std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();\n\
         }}\n",
        early.display(),
        marker.display(),
        Path::new(&real_git).display()
    );
    f.write(
        "repo/Cargo.toml",
        "[package]\nname = \"tiny\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
    );
    f.write("repo/src/lib.rs", PASSING_LIB);
    f.write("repo/build.rs", &build);
    git_ok(&f.path("repo"), &["init", "-q"]);
    git_ok(&f.path("repo"), &["add", "-A"]);
    git_ok(&f.path("repo"), &["commit", "-q", "-m", "base"]);
    let real = std::env::var("CARGO").unwrap();
    let path = std::env::join_paths(
        [early.clone()]
            .into_iter()
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let (ok, out) =
        run_gate_process(&f, &f.path("repo"), &["test"], Some(&real), &[("PATH", path)]);
    assert!(early.join("git").exists(), "the build script did not run:\n{out}");
    assert!(!marker.exists(), "a git a build script planted on PATH ran:\n{out}");
    assert!(!ok, "{out}");
    assert!(
        out.contains(&format!(
            "git now resolves to `{}` (pinned: `{}`) during cargo test --no-run",
            early.join("git").display(),
            Path::new(&real_git).display()
        )),
        "{out}"
    );
}
