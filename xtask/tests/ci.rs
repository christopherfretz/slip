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
    dump_file() { while IFS= read -r line || [ -n \"$line\" ]; do printf '%s\\n' \"$line\"; done < \"$1\"; }\n\
    echo \"$*\" >> \"$FAKE_CARGO_LOG\"\n\
    case \" $* \" in *\" $FAKE_CARGO_FAIL \"*) exit 1 ;; esac\n\
    if [ \"$1\" = metadata ]; then\n\
      if [ -n \"$FAKE_CARGO_META\" ] && [ -f \"$FAKE_CARGO_META\" ]; then\n\
        dump_file \"$FAKE_CARGO_META\"\n\
        exit 0\n\
      fi\n\
      exit 1\n\
    fi\n\
    if [ \"$1\" = test ] && ( ( [ \"$2\" = --no-run ] && [ \"$3\" = --message-format=json-render-diagnostics ] ) || [ \"$2\" = --no-fail-fast ] ); then\n\
      case \" $* \" in\n\
        *\" -p slip_kiln \"*)\n\
          [ -n \"$FAKE_CARGO_KILN_JSON\" ] && [ -f \"$FAKE_CARGO_KILN_JSON\" ] && dump_file \"$FAKE_CARGO_KILN_JSON\"\n\
          ;;\n\
        *)\n\
          [ -n \"$FAKE_CARGO_TEST_JSON\" ] && [ -f \"$FAKE_CARGO_TEST_JSON\" ] && dump_file \"$FAKE_CARGO_TEST_JSON\"\n\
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

fn host_target_triple() -> String {
    test_runner::target_triple_with_env(&common::gate_fixture_env()).expect("host rustc -vV triple")
}

fn write_script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    let full = format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}");
    f.write(rel, &full);
    let path = f.path(rel);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&path);
    path
}

/// Creates a symlink at `rel` to the compiled `fake-cargo` fixture binary and
/// writes its companion `<rel>.cfg`. Unlike a `#!/bin/sh` script, the compiled
/// binary never injects `PWD` or `SHLVL`, so tests observe the exact process
/// environment `ci` passed with no `unset PWD` workaround (WP-246 FR3 H1).
fn write_fake_cargo(f: &Fixture, rel: &str, cfg: &str) -> PathBuf {
    let path = f.path(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let _ = std::fs::remove_file(&path);
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_fake-cargo"), &path).unwrap();
    let mut cfg_path = path.as_os_str().to_os_string();
    cfg_path.push(".cfg");
    std::fs::write(PathBuf::from(cfg_path), cfg).unwrap();
    path
}

/// Writes a shell script at `<rel>.sh` and fronts it with a compiled
/// `fake-cargo` symlink at `rel` that handles `run --quiet --package xtask --
/// ci-env` natively (honouring `CARGO_TARGET_*_RUNNER`, with no shell in the
/// middle) and delegates all other cargo subcommands to `<rel>.sh`.
fn write_cargo_script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    let inner = write_script(f, &format!("{rel}.sh"), body);
    write_fake_cargo(
        f,
        rel,
        &format!(
            "real_xtask={}\ncapture_test_runner=1\nexec={}\n",
            env!("CARGO_BIN_EXE_xtask"),
            inner.display()
        ),
    )
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

struct FakeEnv {
    f: Fixture,
    cargo: PathBuf,
    log: PathBuf,
    xtask_log: PathBuf,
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
    #[allow(clippy::too_many_lines, reason = "builds complete fake workspace fixture")]
    fn new(tag: &str, test_targets: &[(&str, &str)]) -> Self {
        let f = Fixture::new(tag);
        f.write("bin/cargo", FAKE);
        let cargo = f.path("bin/cargo");
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
        common::wait_executable(&cargo);
        let log = f.path("log");
        let xtask_log = f.path("xtask.log");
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
        let def_lib_src = f.path("crates/fake_default/src/lib.rs");
        let mut def_targets_json = vec![format!(
            r#"{{"name":"fake_default","kind":["lib"],"src_path":"{}","test":false,"doctest":true}}"#,
            json_escape(&def_lib_src.to_string_lossy())
        )];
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
                let kiln_lib_src = f.path("crates/slip_kiln/src/lib.rs");
                format!(
                    r#"{{"name":"slip_kiln","kind":["lib"],"src_path":"{}","test":false,"doctest":true}},{{"name":"kiln_check","kind":["test"],"src_path":"{}","test":true}}"#,
                    json_escape(&kiln_lib_src.to_string_lossy()),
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
        Self {
            f,
            cargo,
            log,
            xtask_log,
            meta,
            test_json,
            kiln_json,
            target_dir,
            markers,
            cargo_home,
        }
    }

    fn step_env(&self) -> ci::StepEnv {
        let mut vars = common::gate_fixture_env();
        if let Some(rustc) = std::env::var_os("RUSTC") {
            common::set_fixture_env(&mut vars, "RUSTC", rustc);
        }
        common::set_fixture_env(&mut vars, "SLIP_TEST_ROOT", self.f.root().as_os_str());
        common::set_fixture_env(&mut vars, "CARGO_TARGET_DIR", self.target_dir.as_os_str());
        common::set_fixture_env(&mut vars, "CARGO_HOME", self.cargo_home.as_os_str());
        let mut env = ci::StepEnv::from_vars(vars, None, 4);
        env.probe_runner = Some(PathBuf::from(env!("CARGO_BIN_EXE_xtask")));
        env
    }

    fn xtask_cmd(&self, a: &[&str], fail: &str) -> Command {
        let wrap = self.wrapped(fail);
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
        // Strip ambient `SLIP_*` and `KILN_*` vars so tests are hermetic
        // regardless of caller shell exports (e.g. `SLIP_TEST_THREADS=1`).
        // Do NOT strip `CARGO_TARGET_*_RUNNER` (WP-246 FR3 H1): tests must
        // pass under the host's configured target runner without hiding it.
        for (k, _) in std::env::vars_os() {
            if let Some(ks) = k.to_str()
                && (ks.starts_with("SLIP_") || ks.starts_with("KILN_"))
            {
                cmd.env_remove(&k);
            }
        }
        cmd.arg("ci")
            .args(a)
            .env("CARGO", &wrap)
            .env("CARGO_HOME", &self.cargo_home)
            .env("CARGO_TARGET_DIR", &self.target_dir)
            .env("SLIP_TEST_ROOT", self.f.root())
            .env_remove("CARGO_BUILD_TARGET")
            .env_remove("MAKEFLAGS");
        cmd
    }

    fn wrapped(&self, fail: &str) -> PathBuf {
        write_fake_cargo(
            &self.f,
            "bin/wrap",
            &format!(
                "real_xtask={}\n\
                 capture_test_runner=1\n\
                 exec={}\n\
                 env.FAKE_CARGO_LOG={}\n\
                 env.FAKE_CARGO_FAIL={fail}\n\
                 env.FAKE_CARGO_META={}\n\
                 env.FAKE_CARGO_TEST_JSON={}\n\
                 env.FAKE_CARGO_KILN_JSON={}\n",
                env!("CARGO_BIN_EXE_xtask"),
                self.cargo.display(),
                self.log.display(),
                self.meta.display(),
                self.test_json.display(),
                self.kiln_json.display(),
            ),
        )
    }

    fn fake_xtask(&self, fail: &str) -> PathBuf {
        let clang_line = host_clang_oracle_line().replace('\'', "'\\''");
        write_script(
            &self.f,
            "bin/fake-xtask",
            &format!(
                "echo \"$*\" >> '{}'\n\
                 case \" $* \" in *\" {fail} \"*) exit 1 ;; esac\n\
                 printf '%s\\n' '{clang_line}'\n\
                 exit 0\n",
                self.xtask_log.display(),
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

/// Replaces the per-step random sentinel `--config target.'cfg(not(slip_ci_<16hex>))'.runner=[...]`
/// in fake-cargo logs with a deterministic placeholder `<SENTINEL>`.
fn normalise_cargo_log(log: &str) -> String {
    log.lines()
        .map(|line| {
            if let Some((head, tail)) = line.split_once("--config target.'cfg(not(slip_ci_")
                && let Some((_, after)) = tail.split_once("','ci-run-test']")
            {
                return format!("{head}--config <SENTINEL>{after}");
            }
            line.to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
        + if log.ends_with('\n') { "\n" } else { "" }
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
        normalise_cargo_log(&log),
        "fmt --all --check\n\
         clippy --all-targets -- -D warnings\n\
         test --no-run --message-format=json-render-diagnostics\n\
         metadata --no-deps --format-version 1\n\
         test --no-run --config <SENTINEL>\n\
         test --no-fail-fast --config <SENTINEL> -- --show-output\n"
    );
}

// WP-206 / Design 258r: `B` (`cargo test --no-fail-fast … -- --show-output`)
// runs doc tests and any in-place tests; its failure (`B_ok == false`) fails
// the step even when no postponed binary fails.
#[test]
fn wp206_doc_tests_are_run_and_failure_fails_step() {
    let (code, out, log) = run_binary(&["--step", "test"], "--no-fail-fast", "doctest-fail");
    assert_eq!(code, Some(1), "{out}");
    assert_eq!(
        normalise_cargo_log(&log),
        "test --no-run --message-format=json-render-diagnostics\n\
         metadata --no-deps --format-version 1\n\
         test --no-run --config <SENTINEL>\n\
         test --no-fail-fast --config <SENTINEL> -- --show-output\n"
    );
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
    let env = FakeEnv::new("keep", &[("alpha", "echo alpha-ok")]);
    let wrap = env.wrapped("--check");
    let xtask = env.fake_xtask("");
    let opts = ci::parse_args(&args(&[
        "--keep-going",
        "--step",
        "fmt",
        "--step",
        "test",
        "--step",
        "transform",
    ]))
    .unwrap();
    let step_env = env.step_env();
    let mut out = Vec::new();
    let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &xtask, &step_env, &mut out);
    let out = String::from_utf8(out).unwrap();
    assert!(!ok, "{out}");
    assert_eq!(
        normalise_gate_lines(&out),
        [
            "==> fmt",
            "fmt: FAILED",
            "==> test",
            "test: ok (Ts; 1 binary, longest alpha Ts)",
            "==> transform",
            "transform: no transform tests yet (spec/harness.md §6)",
            "transform: ok (Ts)",
            "ci: FAILED (fmt)",
        ]
    );
}

// §2: the full gate, over a fixture so the `lint` step is deterministic:
// the order of all nine steps, cargo's commands, and direct xtask spawn.
#[test]
fn s2_full_gate_order() {
    let env = FakeEnv::new("full", &[("alpha", "echo alpha-ok")]);
    let wrap = env.wrapped("");
    let xtask = env.fake_xtask("");
    let opts = ci::parse_args(&[]).unwrap();
    let step_env = env.step_env();
    let mut out = Vec::new();
    let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &xtask, &step_env, &mut out);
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
        normalise_cargo_log(&std::fs::read_to_string(&env.log).unwrap()),
        format!(
            "fmt --all --check\n\
             clippy --all-targets -- -D warnings\n\
             test --no-run --message-format=json-render-diagnostics\n\
             metadata --no-deps --format-version 1\n\
             test --no-run --config <SENTINEL>\n\
             test --no-fail-fast --config <SENTINEL> -- --show-output\n\
             clippy {k} --all-targets -- -D warnings\n\
             test --no-run --message-format=json-render-diagnostics {k}\n\
             metadata --no-deps --format-version 1\n\
             test --no-run {k} --config <SENTINEL>\n\
             test --no-fail-fast {k} --config <SENTINEL> -- --show-output\n\
             check --workspace --release --all-targets\n"
        )
    );
    assert_eq!(std::fs::read_to_string(&env.xtask_log).unwrap(), "transform --clang-lint\n");
}

// §2 and §3: the `lint` step reports the violations and fails the gate.
#[test]
fn s2_lint_step_fails_on_violations() {
    let f = Fixture::new("lintstep");
    f.write("docs/x.md", "[a](missing.md)\n");
    let opts = Options { steps: vec!["lint"], keep_going: false, ..Options::default() };
    let step_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let mut out = Vec::new();
    assert!(!ci::run(
        &opts,
        f.root(),
        "/nonexistent/cargo".as_ref(),
        Path::new("/nonexistent/xtask"),
        &step_env,
        &mut out,
    ));
    let out = String::from_utf8(out).unwrap();
    let (first, rest) = out.split_once('\n').expect("host line + step output");
    assert!(first.starts_with("host: "), "{out}");
    assert_eq!(
        rest,
        "==> lint\ndocs/x.md:1: doc-links: link `missing.md` points at no file\nlint: FAILED\n\
         skips: none\nci: FAILED (lint)\n"
    );
}

// §2: a cargo that cannot be started fails the gate loudly.
#[test]
fn s2_missing_cargo_fails_the_step() {
    let f = Fixture::new("nocargo");
    let opts = Options { steps: vec!["fmt"], keep_going: false, ..Options::default() };
    let step_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let mut out = Vec::new();
    assert!(!ci::run(
        &opts,
        f.root(),
        "/nonexistent/cargo".as_ref(),
        Path::new("/nonexistent/xtask"),
        &step_env,
        &mut out,
    ));
    let out = String::from_utf8(out).unwrap();
    let (first, rest) = out.split_once('\n').expect("host line + step output");
    assert!(first.starts_with("host: "), "{out}");
    assert!(
        rest.starts_with("cannot run `/nonexistent/cargo run --quiet --package xtask -- ci-env`: "),
        "{out}"
    );
    assert!(rest.ends_with("ci: FAILED (cargo-env)\n"), "{out}");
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
    let xtask = env.fake_xtask("");
    let opts = Options { steps: vec!["transform"], keep_going: false, ..Options::default() };
    let step_env = env.step_env();
    for _ in 0..2 {
        let mut out = Vec::new();
        assert!(ci::run(&opts, env.f.root(), wrap.as_os_str(), &xtask, &step_env, &mut out));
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
        assert!(!env.xtask_log.exists());
        std::fs::create_dir_all(env.f.path("tests/transform/rename")).unwrap();
    }
}

// §2: with one transform test the step runs `<xtask> transform` directly, and
// its failure fails the step.
#[test]
fn s2_transform_step_with_a_test() {
    let env = FakeEnv::new("transform-one", &[("alpha", "echo ok")]);
    env.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
    let opts = Options { steps: vec!["transform"], keep_going: false, ..Options::default() };
    let step_env = env.step_env();
    let wrap = env.wrapped("");
    let xtask = env.fake_xtask("");
    let mut out = Vec::new();
    assert!(ci::run(&opts, env.f.root(), wrap.as_os_str(), &xtask, &step_env, &mut out));
    assert_eq!(
        normalise_gate_lines(&String::from_utf8(out).unwrap()),
        ["==> transform", "transform: ok (Ts)", "ci: ok"]
    );
    assert_eq!(std::fs::read_to_string(&env.xtask_log).unwrap(), "transform\n");
    assert!(!env.log.exists(), "cargo must not run `xtask transform`");
    let fail_xtask = env.fake_xtask("transform");
    let mut out = Vec::new();
    assert!(!ci::run(&opts, env.f.root(), wrap.as_os_str(), &fail_xtask, &step_env, &mut out));
    assert_eq!(
        normalise_gate_lines(&String::from_utf8(out).unwrap()),
        ["==> transform", "transform: FAILED", "ci: FAILED (transform)"]
    );
}

// §2 (WP-177 FR1): the `clang-lint` step runs `<xtask> transform --clang-lint`
// directly, and its failure fails the gate.
#[test]
fn s2_clang_lint_step() {
    let env = FakeEnv::new("clang-lint-step", &[("alpha", "echo ok")]);
    let opts = Options { steps: vec!["clang-lint"], keep_going: false, ..Options::default() };
    let step_env = env.step_env();
    let wrap = env.wrapped("");
    let xtask = env.fake_xtask("");
    let mut out = Vec::new();
    assert!(ci::run(&opts, env.f.root(), wrap.as_os_str(), &xtask, &step_env, &mut out));
    assert_eq!(
        normalise_gate_lines(&String::from_utf8(out).unwrap()),
        ["==> clang-lint", "clang-lint: ok (Ts)", "ci: ok"]
    );
    assert_eq!(std::fs::read_to_string(&env.xtask_log).unwrap(), "transform --clang-lint\n");
    assert!(!env.log.exists(), "cargo must not run `xtask transform --clang-lint`");
    let fail_xtask = env.fake_xtask("--clang-lint");
    let mut out = Vec::new();
    assert!(!ci::run(&opts, env.f.root(), wrap.as_os_str(), &fail_xtask, &step_env, &mut out));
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
        assert!(stdout.contains("0 test executables"), "{stdout}");
        assert!(stdout.contains(&format!("{step}: FAILED")), "{stdout}");
    }
}

// MF3: malformed JSON line and failing `cargo metadata` fail closed.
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

// SF1 / Design 258r (kills M12): `CARGO_TARGET_<TRIPLE>_RUNNER` wraps test
// binaries and appears in the step header; a missing runner fails the step
// cleanly (`ci: FAILED (test)`).
#[test]
fn wp206_m12_runner_env_and_config_wrap_binaries() {
    let host_triple = host_target_triple();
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

    // 2. Missing runner executable fails the step cleanly (`ci: FAILED (test)`).
    let env3 = FakeEnv::new("m12-bad", &[("alpha", "echo alpha-ok")]);
    let out3 = env3
        .xtask_cmd(&["--step", "test"], "")
        .env(&runner_var, "/nonexistent/no-such-runner")
        .output()
        .unwrap();
    let stdout3 = String::from_utf8(out3.stdout).unwrap();
    assert_eq!(out3.status.code(), Some(1), "{stdout3}");
    assert!(stdout3.contains("ci: FAILED (test)\n"), "{stdout3}");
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

// MF-A + SF-D end-to-end: `StepEnv` controls all concurrency/cgroup inputs
// without touching ambient process state.
#[test]
fn wp206_mfa_step_env_controls_concurrency() {
    let env = FakeEnv::new("mfa-step-env", &[("alpha", "echo alpha-ok")]);

    // Explicit `StepEnv`: 8 GiB cgroup, 4 GiB estimate -> mem_cap=2, N=2 (even if
    // ambient env has poisoned `SLIP_CI_JOBS=0` or `CARGO_TARGET_*_RUNNER`).
    let mut step_env = env.step_env();
    step_env.ci_jobs = Some("4".to_owned());
    step_env.est_rss_kb = Some((4 * 1024 * 1024).to_string());
    step_env.rss_cap_kb = Some("0".to_owned());
    step_env.cgroup_memory_max = Some(8 * (1u64 << 30));

    let wrap = env.wrapped("");
    let xtask = env.fake_xtask("");
    let opts = Options { steps: vec!["test"], keep_going: false, ..Options::default() };
    let mut buf = Vec::new();
    let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &xtask, &step_env, &mut buf);
    let text = String::from_utf8(buf).unwrap();
    assert!(ok, "{text}");
    assert!(text.contains("(N=2, ci_jobs=4, mem_cap=2,"), "{text}");
}

#[allow(dead_code)]
fn _assert_types_imported(_: &Path, _: OsString) {}

/// WP-220 ruling 7: the gate does not run `slip_refactor/relocate_render`, whose cases
/// `slip_cli`'s `relocate_render_verify` runs whole, and keeps every other
/// target (of that package too).
#[test]
fn wp220_not_in_gate_drops_relocate_render_only() {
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
        replace_env: false,
        has_runner: false,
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
    let dropped = ci::drop_not_in_gate(&mut specs, &meta);
    assert_eq!(dropped, ["slip_refactor/relocate_render"]);
    let left: Vec<_> = specs.iter().map(|s| s.target_key.clone().unwrap()).collect();
    assert_eq!(left, all[1..]);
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
    assert!(ci::run(
        &opts,
        host.f.root(),
        "/nonexistent/cargo".as_ref(),
        Path::new("/nonexistent/xtask"),
        &step_env,
        &mut out,
    ));
    let text = String::from_utf8(out).unwrap();
    let first = text.lines().next().unwrap_or("");
    let bin_canon = host.bin_dir.canonicalize().unwrap();
    let expected = format!(
        "host: rustc=rustc 1.95.0 (fake12345 2026-04-14); \
         clang++-19=Debian clang version 19.1.7 (fake clang++-19); \
         clang++-19.path={}; \
         clang-19=Debian clang version 19.1.7 (fake clang-19); \
         clang-19.path={}; \
         libc++=19.1.7; libstdc++=14; kiln=7445c40de; host_root={}",
        bin_canon.join("clang++-19").display(),
        bin_canon.join("clang-19").display(),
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
        let ok = ci::run(
            &opts,
            host.f.root(),
            "/nonexistent/cargo".as_ref(),
            Path::new("/nonexistent/xtask"),
            &step_env,
            &mut out,
        );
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
        line1.contains(
            "; clang++-19=missing; clang++-19.path=missing; \
             clang-19=Debian clang version 19.1.7 (c-only);"
        ),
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
    let bin3b_canon = host3b.bin_dir.canonicalize().unwrap();
    assert!(
        line3b.contains(&format!(
            "; clang++-19=Debian clang version 19.1.7 (fake clang++-19); \
             clang++-19.path={}; clang-19=missing; clang-19.path=missing;",
            bin3b_canon.join("clang++-19").display()
        )),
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
    step_env5.set_gate_var("SLIP_KILN_PIN", "0123456789abcdef");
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
            && line.contains("; clang++-19=missing; clang++-19.path=missing;")
            && line.contains("; clang-19=missing; clang-19.path=missing;")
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
    let xtask = env.fake_xtask("");
    let empty_root = env.f.path("empty_root");
    std::fs::create_dir_all(&empty_root).unwrap();
    let mut step_env = env.step_env();
    step_env.host_root = empty_root;
    // Strip clang/patch/df/rustc from PATH — `--quick` must still skip
    // preflight completely (provide `CARGO_BUILD_TARGET` so the test step can
    // name its capture runner env var without `rustc` on PATH).
    step_env.gate_env = vec![
        (OsString::from("PATH"), env.f.path("empty_bin").into_os_string()),
        (OsString::from("CARGO_BUILD_TARGET"), OsString::from(host_target_triple())),
    ];
    std::fs::create_dir_all(env.f.path("empty_bin")).unwrap();

    let opts = ci::parse_args(&args(&["--quick"])).unwrap();
    assert!(!opts.steps.contains(&"preflight"), "{opts:?}");
    let mut out = Vec::new();
    let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &xtask, &step_env, &mut out);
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
    let fake_cargo = env.wrapped("");
    let fake_xtask = write_script(
        &env.f,
        "bin/xtask-xform-skip",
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
    let ok = ci::run(&opts, env.f.root(), fake_cargo.as_os_str(), &fake_xtask, &step_env, &mut out);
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
    let ok2 =
        ci::run(&opts_req, env.f.root(), fake_cargo.as_os_str(), &fake_xtask, &step_env, &mut out2);
    let text2 = String::from_utf8(out2).unwrap();
    assert!(!ok2, "{text2}");
    assert!(text2.contains("ci: FAILED (skips)\n"), "{text2}");
}

/// WP-240 FR2 MF-A / Design 258r: both `test` and `kiln` steps' cargo test
/// invocations (A0 and B, which runs doc tests too) MUST carry
/// `SLIP_REQUIRE_ALL=1`, whether the caller left it unset or exported another
/// value.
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
    let cargo = write_cargo_script(
        &env.f,
        "bin/cargo-doc-env",
        &format!(
            "if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
             if [ \"$1\" = test ] && [ \"$2\" = --no-run ] && [ \"$3\" = --message-format=json-render-diagnostics ]; then\n\
               echo \"A0 $1 $2 REQUIRE_ALL=${{SLIP_REQUIRE_ALL-unset}}\" >> '{log}'\n\
               case \" $* \" in\n\
                 *\" -p slip_kiln \"*) cat '{kiln}' ;;\n\
                 *) cat '{test}' ;;\n\
               esac\n\
               exit 0\n\
             fi\n\
             if [ \"$1\" = test ] && [ \"$2\" = --no-fail-fast ]; then\n\
               echo \"B $1 $2 REQUIRE_ALL=${{SLIP_REQUIRE_ALL-unset}}\" >> '{log}'\n\
               case \" $* \" in\n\
                 *\" -p slip_kiln \"*) cat '{kiln}' ;;\n\
                 *) cat '{test}' ;;\n\
               esac\n\
               exit 0\n\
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
    assert_eq!(
        logged,
        "A0 test --no-run REQUIRE_ALL=1\n\
         B test --no-fail-fast REQUIRE_ALL=1\n\
         A0 test --no-run REQUIRE_ALL=1\n\
         B test --no-fail-fast REQUIRE_ALL=1\n",
        "{tag}: A0 and B must receive SLIP_REQUIRE_ALL=1 on both test and kiln steps:\n{stdout}"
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
    //     the caller exports (SF-B, kills M-E7).
    for caller in [None, Some("1"), Some("0")] {
        let tag = caller.map_or("unset".to_owned(), |v| format!("caller-{v}"));
        let env_xf = FakeEnv::new(&format!("wp240-xform-no-req-{tag}"), &[("alpha", "echo ok")]);
        env_xf.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
        let xf_log = env_xf.f.path("xf.log");
        let clang_line = host_clang_oracle_line().replace('\'', "'\\''");
        let xf_cargo = env_xf.wrapped("");
        let xf_xtask = write_script(
            &env_xf.f,
            "bin/xtask-xf-env",
            &format!(
                "printf '%s\\n' '{clang_line}'\n\
                 echo \"$* REQUIRE_ALL=${{SLIP_REQUIRE_ALL-unset}}\" >> '{}'\nexit 0\n",
                xf_log.display()
            ),
        );
        let mut vars = common::gate_fixture_env();
        common::set_fixture_env(&mut vars, "SLIP_TEST_ROOT", env_xf.f.root().as_os_str());
        common::set_fixture_env(&mut vars, "CARGO_TARGET_DIR", env_xf.target_dir.as_os_str());
        common::set_fixture_env(&mut vars, "CARGO_HOME", env_xf.cargo_home.as_os_str());
        if let Some(v) = caller {
            common::set_fixture_env(&mut vars, ci::REQUIRE_ALL, v);
        } else {
            common::remove_fixture_env(&mut vars, ci::REQUIRE_ALL);
        }
        let step_env = ci::StepEnv::from_vars(vars, None, 4);
        let opts = Options {
            steps: vec!["transform", "clang-lint"],
            keep_going: false,
            require_no_skips: Vec::new(),
        };
        let mut out_xf = Vec::new();
        let ok = ci::run(
            &opts,
            env_xf.f.root(),
            xf_cargo.as_os_str(),
            &xf_xtask,
            &step_env,
            &mut out_xf,
        );
        let stdout_xf = String::from_utf8(out_xf).unwrap();
        assert!(ok, "{tag}: {stdout_xf}");
        let xf_logged = std::fs::read_to_string(&xf_log).unwrap_or_default();
        assert_eq!(
            xf_logged, "transform REQUIRE_ALL=unset\ntransform --clang-lint REQUIRE_ALL=unset\n",
            "{tag}: transform and clang-lint must run without SLIP_REQUIRE_ALL:\n{stdout_xf}"
        );
    }

    // (c) `SLIP_CI_REQUIRE_NO_SKIPS` newline-separated entries.
    assert_eq!(
        ci::parse_require_no_skips_env(Some("  libc++ \n\n chmod 0311 ; cmake \n")),
        vec!["libc++".to_owned(), "chmod 0311".to_owned(), "cmake".to_owned()]
    );
}

/// WP-240 FR2 MF-A bug-class audit (kills V2): pair-test variables
/// (`SLIP_DIGEST_ONLY`, `SLIP_TEST_THREADS`, `SLIP_DIGEST_DERIVED`,
/// `SLIP_DIGEST_TIMES`) are excluded from the gate environment for EVERY
/// cargo subcommand and directly spawned `xtask` step (`fmt`, `clippy`,
/// `test`, `kiln`, `transform`, `clang-lint`, `release`), not only from test
/// binaries.
#[test]
fn wp240_cargo_command_strips_pair_test_vars_from_all_steps() {
    let env_strip = FakeEnv::new("wp240-cargo-strip", &[("alpha", "echo ok")]);
    env_strip.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
    let cargo_seen = env_strip.f.path("cargo_seen.log");
    let xtask_seen = env_strip.f.path("xtask_seen.log");
    let clang_line = host_clang_oracle_line().replace('\'', "'\\''");
    let strict_cargo = write_cargo_script(
        &env_strip.f,
        "bin/cargo-strict",
        &format!(
            "for v in SLIP_DIGEST_ONLY SLIP_TEST_THREADS SLIP_DIGEST_DERIVED SLIP_DIGEST_TIMES; do\n\
               eval \"val=\\${{$v-}}\"\n\
               if [ -n \"$val\" ]; then echo \"CARGO_LEAKED $v=$val on $*\" >&2; exit 44; fi\n\
             done\n\
             echo \"$*\" >> '{seen}'\n\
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
    let strict_xtask = write_script(
        &env_strip.f,
        "bin/xtask-strict",
        &format!(
            "for v in SLIP_DIGEST_ONLY SLIP_TEST_THREADS SLIP_DIGEST_DERIVED SLIP_DIGEST_TIMES; do\n\
               eval \"val=\\${{$v-}}\"\n\
               if [ -n \"$val\" ]; then echo \"XTASK_LEAKED $v=$val on $*\" >&2; exit 44; fi\n\
             done\n\
             echo \"$*\" >> '{seen}'\n\
             printf '%s\\n' '{clang_line}'\n\
             exit 0\n",
            seen = xtask_seen.display(),
        ),
    );
    let vars = vec![
        (OsString::from("PATH"), std::env::var_os("PATH").unwrap_or_default()),
        (OsString::from("SLIP_TEST_ROOT"), env_strip.f.root().as_os_str().to_os_string()),
        (OsString::from("CARGO_TARGET_DIR"), env_strip.target_dir.as_os_str().to_os_string()),
        (OsString::from("CARGO_HOME"), env_strip.cargo_home.as_os_str().to_os_string()),
        (OsString::from("SLIP_DIGEST_ONLY"), OsString::from("narrow_only")),
        (OsString::from("SLIP_TEST_THREADS"), OsString::from("1")),
        (OsString::from("SLIP_DIGEST_DERIVED"), OsString::from("1")),
        (OsString::from("SLIP_DIGEST_TIMES"), OsString::from("1")),
    ];
    let step_env = ci::StepEnv::from_vars(vars, None, 4);
    let opts = Options {
        steps: vec!["fmt", "clippy", "test", "kiln", "transform", "clang-lint", "release"],
        keep_going: false,
        require_no_skips: Vec::new(),
    };
    let mut out_strip = Vec::new();
    let ok = ci::run(
        &opts,
        env_strip.f.root(),
        strict_cargo.as_os_str(),
        &strict_xtask,
        &step_env,
        &mut out_strip,
    );
    let stdout_strip = String::from_utf8(out_strip).unwrap();
    assert!(ok, "pair-test vars leaked into cargo/xtask:\nstdout:\n{stdout_strip}");
    let seen = std::fs::read_to_string(&cargo_seen).unwrap_or_default();
    for expected_sub in [
        "fmt --all --check",
        "clippy --all-targets -- -D warnings",
        "test --no-fail-fast",
        "check --workspace --release --all-targets",
    ] {
        assert!(seen.contains(expected_sub), "missing `{expected_sub}` in:\n{seen}");
    }
    let xseen = std::fs::read_to_string(&xtask_seen).unwrap_or_default();
    assert_eq!(xseen, "transform\ntransform --clang-lint\n", "unexpected xtask log:\n{xseen}");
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

/// WP-246 (review 240d N-I, probe `zz_d3_slip_clang_passes_through_unchecked`,
/// kills M-E3 & M-E5a): a caller's tool overrides (`SLIP_CLANG`, `SLIP_CLANGXX`,
/// `SLIP_BIN`, `KILN_RESOURCE_DIR`, `CCC_OVERRIDE_OPTIONS`) never reach
/// `transform` or `clang-lint` — checked BOTH via `ci::run` with a fake `xtask`
/// AND via the real `xtask` binary with the overrides in its OS environment.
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
        env.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
        let log = env.f.path("xf.log");
        let fake_cargo = env.wrapped("");
        let fake_xtask = write_script(
            &env.f,
            "bin/xtask-xf-tools",
            &format!(
                "printf '%s\\n' '{clang_line}'\n\
                 echo \"$* {WP246_SEEN}\" >> '{}'\nexit 0\n",
                log.display()
            ),
        );
        let mut vars = common::gate_fixture_env();
        common::set_fixture_env(&mut vars, "SLIP_TEST_ROOT", env.f.root().as_os_str());
        common::set_fixture_env(&mut vars, "CARGO_TARGET_DIR", env.target_dir.as_os_str());
        common::set_fixture_env(&mut vars, "CARGO_HOME", env.cargo_home.as_os_str());
        for (k, v) in *caller {
            common::set_fixture_env(&mut vars, k, v);
        }
        let step_env = ci::StepEnv::from_vars(vars, None, 4);
        let opts = Options {
            steps: vec!["transform", "clang-lint"],
            keep_going: false,
            require_no_skips: Vec::new(),
        };
        let mut out = Vec::new();
        let ok =
            ci::run(&opts, env.f.root(), fake_cargo.as_os_str(), &fake_xtask, &step_env, &mut out);
        let stdout = String::from_utf8(out).unwrap();
        assert!(ok, "{caller:?}: {stdout}");
        assert!(stdout.starts_with("host: "), "{caller:?}: {stdout}");
        assert_eq!(
            std::fs::read_to_string(&log).unwrap_or_default(),
            format!(
                "transform {WP246_ALL_UNSET}\n\
                 transform --clang-lint {WP246_ALL_UNSET}\n"
            ),
            "{caller:?}: transform and clang-lint must run without the tool overrides:\n{stdout}"
        );
    }

    // Real OS process env test (kills M-E3: no `env_clear` on direct-spawned `xtask`):
    // spawn the real `xtask` binary with `SLIP_CLANG` pointing at a bogus compiler
    // and `CCC_OVERRIDE_OPTIONS="# +-E"` exported in the OS environment.
    let f = Fixture::empty("wp246-xform-os-env");
    let root = f.root().canonicalize().unwrap();
    write_minimal_clang_lint_workspace(&f);
    let fake_cargo = write_cargo_script(&f, "bin/cargo-ci-env", "exit 0\n");
    let mut os_cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
    for (k, _) in std::env::vars_os() {
        if let Some(ks) = k.to_str()
            && (ks.starts_with("SLIP_") || ks.starts_with("KILN_"))
        {
            os_cmd.env_remove(&k);
        }
    }
    let out = os_cmd
        .args(["ci", "--step", "clang-lint"])
        .env("CARGO", &fake_cargo)
        .env("CARGO_MANIFEST_DIR", root.join("xtask"))
        .env("SLIP_TEST_ROOT", &root)
        .env("SLIP_CLANG", "/nonexistent/decoy-clang++")
        .env("CCC_OVERRIDE_OPTIONS", "# +-E +-Wno-unused-command-line-argument")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "real xtask direct spawn must not inherit OS SLIP_CLANG or CCC_OVERRIDE_OPTIONS:\n\
         stdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("ci: ok\n"), "{stdout}");
    assert!(
        stdout.contains("ci: note: not in the gate environment: SLIP_CLANG\n"),
        "note must list excluded SLIP_CLANG:\n{stdout}"
    );
}

/// WP-246 bug-class audit + F2 + F3 (kills M-E5a..c & R2 empty-value mutant):
/// no cargo command of any step (`fmt`, `clippy`, `test --no-run`, `metadata`,
/// `test --doc`, `kiln`'s clippy, `release`), no directly spawned `xtask`
/// (`transform`, `clang-lint`), and no test binary of `test` or `kiln` sees a
/// caller's `SLIP_CLANG`, `SLIP_CLANGXX`, `SLIP_BIN`, `KILN_RESOURCE_DIR`, or
/// `CCC_OVERRIDE_OPTIONS` — whether exported non-empty OR empty (`""`).
#[test]
#[allow(clippy::too_many_lines, reason = "checks non-empty and empty overrides across all steps")]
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
        let cargo = write_cargo_script(
            &env.f,
            "bin/cargo-tools",
            &format!(
                "echo \"$1 $2 {WP246_SEEN}\" >> '{seen}'\n\
                 if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
                 if [ \"$1\" = test ] && ( ( [ \"$2\" = --no-run ] && [ \"$3\" = --message-format=json-render-diagnostics ] ) || [ \"$2\" = --no-fail-fast ] ); then\n\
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
        let steps = ["fmt", "clippy", "test", "kiln", "release"];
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
            "{tag}: a cargo command or test binary saw a tool override:\n{stdout}"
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
            "test --no-fail-fast",
            "metadata --no-deps",
            "clippy -p",
            "check --workspace",
        ] {
            assert!(firsts.iter().any(|f| f.starts_with(want)), "{tag}: no `{want}` in:\n{seen}");
        }

        // Also check direct-spawned `xtask` (`transform` and `clang-lint`).
        env.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
        let xseen = env.f.path("xseen.log");
        let fake_xtask = write_script(
            &env.f,
            "bin/xtask-tools",
            &format!(
                "echo \"$* {WP246_SEEN}\" >> '{}'\nprintf '%s\\n' '{clang_line}'\nexit 0\n",
                xseen.display()
            ),
        );
        let mut vars = common::gate_fixture_env();
        common::set_fixture_env(&mut vars, "SLIP_TEST_ROOT", env.f.root().as_os_str());
        common::set_fixture_env(&mut vars, "CARGO_TARGET_DIR", env.target_dir.as_os_str());
        common::set_fixture_env(&mut vars, "CARGO_HOME", env.cargo_home.as_os_str());
        for (k, v) in caller {
            common::set_fixture_env(&mut vars, k, v);
        }
        let step_env = ci::StepEnv::from_vars(vars, None, 4);
        let opts = Options {
            steps: vec!["transform", "clang-lint"],
            keep_going: false,
            require_no_skips: Vec::new(),
        };
        let mut xout = Vec::new();
        assert!(ci::run(&opts, env.f.root(), cargo.as_os_str(), &fake_xtask, &step_env, &mut xout));
        let xlogged = std::fs::read_to_string(&xseen).unwrap_or_default();
        assert_eq!(
            xlogged,
            format!("transform {WP246_ALL_UNSET}\ntransform --clang-lint {WP246_ALL_UNSET}\n"),
            "{tag}: direct xtask saw a tool override:\n{xlogged}"
        );
    }
}

/// WP-246 FR2 (Design 246r §4, kills M-E1, M-E2, M-E4, M-E5a..h, M-E6):
/// with `ZZ_UNLISTED` and every formerly listed variable exported in the real
/// OS environment, over the FULL gate order (`preflight`, `lint`, `fmt`,
/// `clippy`, `test`, `kiln`, `transform`, `clang-lint`, `release`), EVERY
/// process the gate starts — `--version` probes (`rustc`, `clang++-19`,
/// `clang-19`), `git` probe, `rustc -vV`, cargo commands, test binaries, and
/// direct-spawned `xtask` — dumps its entire environment. Every variable name
/// seen is on the allow-list or gate-set, and every listed variable retains
/// the caller's exact value.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "end-to-end gate environment audit across every child process"
)]
fn wp246_only_the_gate_environment_reaches_children() {
    let env = FakeEnv::new("wp246-gate-env", &[("alpha", "echo alpha-ok")]);
    // Write a minimal valid `migrate` fixture so `clang-lint` runs the fake
    // `clang++-19` through the real direct-spawned `xtask` binary too!
    env.f.write(
        "tests/transform/migrate/one/test.txt",
        "spec: namespace-migration §5.1\nrun: migrate --from legacy --to acme\n\
         state: verified\nxfail: fixture only\n",
    );
    env.f.write("tests/transform/migrate/one/why.md", "WP-246 gate env probe.\n");
    env.f.write("tests/transform/migrate/one/expect.txt", "state verified\n");
    env.f.write(
        "tests/transform/migrate/one/pre/a.cpp",
        "namespace legacy { int f() { return 1; } }\n",
    );
    env.f.write(
        "tests/transform/migrate/one/post/a.cpp",
        "namespace acme { int f() { return 1; } }\n",
    );

    let dumps = env.f.path("env_dumps");
    std::fs::create_dir_all(&dumps).unwrap();
    let fake_bin = env.f.path("fake_bin");
    let fake_root = env.f.path("fake_root");
    std::fs::create_dir_all(&fake_bin).unwrap();
    std::fs::create_dir_all(&fake_root).unwrap();
    env.f.write("fake_root/usr/lib/llvm-19/include/c++/v1/ranges", "// ranges\n");
    env.f.write(
        "fake_root/usr/lib/llvm-19/include/c++/v1/__config",
        "#define _LIBCPP_VERSION 190107\n",
    );
    env.f.write("fake_root/usr/include/c++/14/cstddef", "// cstddef\n");
    // No `kiln/.git` directory so `probe_kiln_pin` MUST invoke `git` on PATH!

    // Fake `rustc`, `clang++-19`, `clang-19`, `git`, test binaries, and `cargo`:
    // each is fronted by the compiled `fake-cargo` binary, which dumps its own
    // exact pre-shell environment to `<dumps>/<tag>.env` (no `unset PWD` hack!)
    // before delegating to the stub shell script.
    let rustc_sh = write_script(
        &env.f,
        "fake_bin/rustc.sh",
        "if [ \"$1\" = -vV ]; then\n  echo 'rustc 1.95.0 (fake)'\n  echo 'host: aarch64-unknown-linux-gnu'\n  exit 0\nfi\n\
         echo 'rustc 1.95.0 (fake12345 2026-04-14)'\nexit 0\n",
    );
    let _ = write_fake_cargo(
        &env.f,
        "fake_bin/rustc",
        &format!(
            "dump_env_by_arg1={d}|-vV|probe-rustc-vV.env\n\
             dump_env_default={d}|probe-rustc-ver.env\n\
             exec={}\n",
            rustc_sh.display(),
            d = dumps.display(),
        ),
    );
    let clangpp_sh = write_script(
        &env.f,
        "fake_bin/clang++-19.sh",
        "if [ \"$1\" = --version ]; then\n  echo 'Debian clang version 19.1.7 (fake-pp)'\n  exit 0\nfi\n\
         prev=; mf=; f=\n\
         for a in \"$@\"; do [ \"$prev\" = -c ] && f=$a; [ \"$prev\" = -MF ] && mf=$a; prev=$a; done\n\
         if [ -n \"$f\" ] && grep -q '\"not an int\"' \"$f\" 2>/dev/null; then exit 1; fi\n\
         [ -n \"$mf\" ] && printf 'dep: %s\\n' \"$f\" > \"$mf\"\n\
         exit 0\n",
    );
    let _ = write_fake_cargo(
        &env.f,
        "fake_bin/clang++-19",
        &format!(
            "dump_env_by_arg1={d}|--version|probe-clangpp-ver.env\n\
             dump_env_default={d}|xtask-clangpp-compile.env\n\
             exec={}\n",
            clangpp_sh.display(),
            d = dumps.display(),
        ),
    );
    let clangc_sh = write_script(
        &env.f,
        "fake_bin/clang-19.sh",
        "echo 'Debian clang version 19.1.7 (fake-c)'\nexit 0\n",
    );
    let _ = write_fake_cargo(
        &env.f,
        "fake_bin/clang-19",
        &format!(
            "dump_env={}/probe-clangc-ver.env\nexec={}\n",
            dumps.display(),
            clangc_sh.display()
        ),
    );
    let git_sh = write_script(
        &env.f,
        "fake_bin/git.sh",
        "case \" $* \" in *\" HEAD:kiln \"*) echo '0123456789abcdef0123456789abcdef01234567'; exit 0 ;; esac\nexit 1\n",
    );
    let _ = write_fake_cargo(
        &env.f,
        "fake_bin/git",
        &format!("dump_env={}/probe-git.env\nexec={}\n", dumps.display(), git_sh.display()),
    );
    for tool in ["patch", "df", "python3", "cmake", "make"] {
        let _ = write_script(&env.f, &format!("fake_bin/{tool}"), "exit 0\n");
    }

    // Overwrite `alpha` and `kiln_check` binaries to dump their exact pre-shell env.
    let alpha_sh = write_script(
        &env.f,
        "bins/alpha.sh",
        &format!(": > '{}/alpha'\nexit 0\n", env.markers.display()),
    );
    let _ = write_fake_cargo(
        &env.f,
        "bins/alpha",
        &format!("dump_env={}/bin-alpha.env\nexec={}\n", dumps.display(), alpha_sh.display()),
    );
    let kiln_sh = write_script(
        &env.f,
        "bins/kiln_check.sh",
        &format!(": > '{}/kiln_check'\nexit 0\n", env.markers.display()),
    );
    let _ = write_fake_cargo(
        &env.f,
        "bins/kiln_check",
        &format!("dump_env={}/bin-kiln.env\nexec={}\n", dumps.display(), kiln_sh.display()),
    );

    // Fake cargo dumping its exact pre-shell env on every cargo step.
    let cargo_seq = env.f.path("cargo.seq");
    let fake_cargo_sh = write_script(
        &env.f,
        "bin/cargo-dump-all.sh",
        &format!(
            "echo \"$*\" >> '{seq}'\n\
             if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
             if [ \"$1\" = test ] && ( ( [ \"$2\" = --no-run ] && [ \"$3\" = --message-format=json-render-diagnostics ] ) || [ \"$2\" = --no-fail-fast ] ); then\n\
               case \" $* \" in\n\
                 *\" -p slip_kiln \"*) cat '{kiln}' ;;\n\
                 *) cat '{test}' ;;\n\
               esac\n\
             fi\n\
             exit 0\n",
            seq = cargo_seq.display(),
            meta = env.meta.display(),
            kiln = env.kiln_json.display(),
            test = env.test_json.display(),
        ),
    );
    let fake_cargo = write_fake_cargo(
        &env.f,
        "bin/cargo-dump-all",
        &format!(
            "real_xtask={}\n\
             capture_test_runner=1\n\
             dump_env_cargo_dir={}\n\
             exec={}\n",
            env!("CARGO_BIN_EXE_xtask"),
            dumps.display(),
            fake_cargo_sh.display(),
        ),
    );

    // Put fake_bin BEFORE system PATH so probes hit our logging stubs while
    // `env` and `grep` inside scripts remain on PATH.
    let sys_path = std::env::var_os("PATH").unwrap_or_default();
    let combined_path = std::env::join_paths(
        std::iter::once(fake_bin.clone()).chain(std::env::split_paths(&sys_path)),
    )
    .unwrap();

    // Every formerly listed / unlisted variable + sentinel exported in caller OS env.
    let unlisted: &[(&str, &str)] = &[
        ("ZZ_UNLISTED", "must-not-leak"),
        ("SLIP_UNLISTED_SENTINEL", "no-slip-prefix"),
        ("KILN_UNLISTED_SENTINEL", "no-kiln-prefix"),
        ("SLIP_CLANG", "/opt/bad-clang++"),
        ("SLIP_CLANGXX", "/opt/bad-clang++"),
        ("SLIP_BIN", "/opt/bad-slip"),
        ("KILN_RESOURCE_DIR", "/opt/bad-res"),
        ("CCC_OVERRIDE_OPTIONS", "# +-E"),
        ("SLIP_P1_LIST", "1"),
        ("SLIP_CASE", "only-one"),
        ("SLIP_PITFALLS_ONLY", "row-1"),
        ("WP172_INSPECT_ITEM9", "1"),
        ("SLIP_WP086_DUMP_LIMIT", "0"),
        ("SLIP_DIGEST_ONLY", "only-one"),
        ("SLIP_TEST_THREADS", "1"),
        ("SLIP_DIGEST_DERIVED", "1"),
        ("SLIP_DIGEST_TIMES", "1"),
        ("CPATH", "/opt/inc-cpath"),
        ("CPLUS_INCLUDE_PATH", "/opt/inc-cxx"),
        ("C_INCLUDE_PATH", "/opt/inc-c"),
        ("KILN_DEFAULT_GCC", "/opt/other-gcc"),
        ("KILN_DEFAULT_LLVM_DIR", "/opt/other-llvm"),
        ("SLIP_VERIFY_SEED", "42"),
        ("SLIP_REDUCE_SEED", "42"),
        ("LD_PRELOAD", "/opt/should-not-load.so"),
        ("LANG", "fr_FR.UTF-8"),
        ("LC_ALL", "fr_FR.UTF-8"),
        ("SLIP_CORPUS_DIR", "/opt/corpus"),
    ];

    // Listed variables with caller values that MUST pass through unchanged.
    let listed_checks: &[(&str, &str)] = &[
        ("TERM", "xterm-wp246-check"),
        ("NO_COLOR", "1"),
        ("RUST_BACKTRACE", "1"),
        ("SLIP_TEST_VOLUME", "strict-vol-check"),
        ("RUSTFLAGS", "-C debuginfo=1"),
    ];

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
    cmd.args([
        "ci",
        "--step",
        "preflight",
        "--step",
        "lint",
        "--step",
        "fmt",
        "--step",
        "clippy",
        "--step",
        "test",
        "--step",
        "kiln",
        "--step",
        "clang-lint",
        "--step",
        "release",
    ])
    .env("PATH", &combined_path)
    .env("CARGO", &fake_cargo)
    .env("CARGO_MANIFEST_DIR", env.f.path("xtask"))
    .env("CARGO_HOME", &env.cargo_home)
    .env("CARGO_TARGET_DIR", &env.target_dir)
    .env("SLIP_TEST_ROOT", env.f.root())
    .env(ci::HOST_ROOT_ENV, &fake_root)
    .env_remove("SLIP_BLESS")
    .env_remove("SLIP_CI_JOBS")
    .env_remove("SLIP_CI_EST_RSS_KB")
    .env_remove("SLIP_TEST_RSS_CAP_KB")
    .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
    .env_remove("CARGO_BUILD_TARGET")
    .env_remove("MAKEFLAGS");
    for (k, _) in std::env::vars_os() {
        if let Some(ks) = k.to_str()
            && ks.starts_with("CARGO_TARGET_")
            && ks.ends_with("_RUNNER")
        {
            cmd.env_remove(&k);
        }
    }
    for &(k, v) in unlisted {
        cmd.env(k, v);
    }
    for &(k, v) in listed_checks {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "full gate failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("ci: ok\n"), "{stdout}");
    assert!(
        stdout.contains("ci: note: not in the gate environment: "),
        "expected courtesy note line:\n{stdout}"
    );

    // Every expected child process dumped its environment.
    let expected_dumps = [
        "probe-rustc-ver.env",
        "probe-rustc-vV.env",
        "probe-clangpp-ver.env",
        "probe-clangc-ver.env",
        "probe-git.env",
        "cargo-fmt---all.env",
        "cargo-clippy---all-targets.env",
        "cargo-test---no-run.env",
        "cargo-test---no-fail-fast.env",
        "cargo-metadata---no-deps.env",
        "cargo-clippy--p-kiln.env",
        "cargo-test---no-run-kiln.env",
        "cargo-test---no-fail-fast-kiln.env",
        "cargo-check---workspace.env",
        "bin-alpha.env",
        "bin-kiln.env",
        "xtask-clangpp-compile.env",
    ];
    for file in expected_dumps {
        let p = dumps.join(file);
        assert!(p.is_file(), "expected dump `{file}` was not produced!\nstdout:\n{stdout}");
        let raw = std::fs::read(&p).unwrap();
        let seen = ci::parse_nul_env(&raw).unwrap_or_else(|e| panic!("{file}: {e}"));
        let is_test_bin = file.starts_with("bin-");
        let is_test_step_cargo = file.starts_with("cargo-test---no-run")
            || file.starts_with("cargo-test---no-fail-fast");
        let is_clang_compile = file == "xtask-clangpp-compile.env";

        for k in seen.keys() {
            let ks = k.to_string_lossy();
            let gate_set = (is_test_bin && (ks == "SLIP_REQUIRE_ALL" || ks == "OUT_DIR"))
                || (is_test_step_cargo && (ks == "SLIP_REQUIRE_ALL" || ks == ci::CI_TEST_PLAN_ENV))
                || (is_clang_compile && ks == "TMPDIR");
            assert!(
                ci::is_gate_env_var(k) || gate_set,
                "{file}: unlisted variable `{ks}` leaked into child environment! seen={seen:?}"
            );
        }
        if !is_test_step_cargo {
            assert!(
                !seen.contains_key(std::ffi::OsStr::new(ci::CI_TEST_PLAN_ENV)),
                "{file}: test plan plumbing var leaked outside test step cargo!"
            );
        }
        for &(unlisted_k, _) in unlisted {
            assert!(
                !seen.contains_key(std::ffi::OsStr::new(unlisted_k)),
                "{file}: unlisted `{unlisted_k}` reached child!"
            );
        }
        for &(listed_k, listed_v) in listed_checks {
            assert_eq!(
                seen.get(std::ffi::OsStr::new(listed_k)).and_then(|v| v.to_str()),
                Some(listed_v),
                "{file}: listed `{listed_k}` did not pass caller's value"
            );
        }
    }
}

/// WP-246 FR2 (Design 246r §2.2 & §4, kills M-D1): `transform` and `clang-lint`
/// are started directly via `<xtask> transform [--clang-lint]` with
/// `CARGO_MANIFEST_DIR=<root>/xtask`, NEVER through cargo.
#[test]
fn wp246_transform_steps_do_not_run_through_cargo() {
    let env = FakeEnv::new("wp246-direct-spawn", &[("alpha", "echo ok")]);
    env.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
    let clang_line = host_clang_oracle_line().replace('\'', "'\\''");
    let xlog = env.f.path("direct-xtask.log");
    let fake_cargo = env.wrapped("");
    let fake_xtask = write_script(
        &env.f,
        "bin/direct-xtask",
        &format!(
            "echo \"ARGS=$* MANIFEST=${{CARGO_MANIFEST_DIR-unset}} UNLISTED=${{ZZ_UNLISTED-unset}}\" >> '{}'\n\
             printf '%s\\n' '{clang_line}'\nexit 0\n",
            xlog.display()
        ),
    );
    let mut vars = common::gate_fixture_env();
    common::set_fixture_env(&mut vars, "SLIP_TEST_ROOT", env.f.root().as_os_str());
    common::set_fixture_env(&mut vars, "CARGO_TARGET_DIR", env.target_dir.as_os_str());
    common::set_fixture_env(&mut vars, "CARGO_HOME", env.cargo_home.as_os_str());
    common::set_fixture_env(&mut vars, "CARGO_MANIFEST_DIR", "/wrong/caller/manifest");
    common::set_fixture_env(&mut vars, "ZZ_UNLISTED", "nope");
    let step_env = ci::StepEnv::from_vars(vars, None, 4);
    let opts = Options {
        steps: vec!["transform", "clang-lint"],
        keep_going: false,
        require_no_skips: Vec::new(),
    };
    let mut out = Vec::new();
    let ok = ci::run(&opts, env.f.root(), fake_cargo.as_os_str(), &fake_xtask, &step_env, &mut out);
    let stdout = String::from_utf8(out).unwrap();
    assert!(ok, "{stdout}");
    let cargo_log = std::fs::read_to_string(&env.log).unwrap_or_default();
    assert!(
        !cargo_log.contains("xtask transform"),
        "cargo must never invoke `xtask transform`:\n{cargo_log}"
    );
    let expected_manifest = env.f.root().join("xtask");
    assert_eq!(
        std::fs::read_to_string(&xlog).unwrap_or_default(),
        format!(
            "ARGS=transform MANIFEST={} UNLISTED=unset\n\
             ARGS=transform --clang-lint MANIFEST={} UNLISTED=unset\n",
            expected_manifest.display(),
            expected_manifest.display(),
        )
    );

    // Missing `xtask` executable fails loudly with `cannot run`.
    let mut err_out = Vec::new();
    let ok_missing = ci::run(
        &opts,
        env.f.root(),
        fake_cargo.as_os_str(),
        Path::new("/nonexistent/replaced-xtask"),
        &step_env,
        &mut err_out,
    );
    let err_text = String::from_utf8(err_out).unwrap();
    assert!(!ok_missing, "{err_text}");
    assert!(err_text.contains("cannot run "), "{err_text}");
}

/// WP-246 FR1 F0 + FR2 G2 (kills M-F0a, M-F0b, M-F0c-path, M-F0c-ver,
/// R-basename, R-dirname): both `transform` and `clang-lint` MUST emit a single
/// `clang: <resolved-abs-path> (<--version first line>)` oracle line matching
/// the `host:` line's `clang++-19.path` and `clang++-19`. Includes decoy named
/// `clang++-19` in another directory (kills R-basename) and same directory with
/// another basename `clang-19` (kills R-dirname).
#[test]
fn wp246_f0_transform_and_clang_lint_oracle_mismatch_fails_step() {
    let host_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let host_info = ci::probe_host(Path::new("/"), &host_env);
    let exp_path = host_info.clang_pp_19_path.as_ref().expect("clang++-19 path");
    let exp_ver = host_info.clang_pp_19.as_ref().expect("clang++-19 version");
    let exp_dir = exp_path.parent().expect("clang++-19 parent dir");
    let good_line = host_info.clang_oracle_line().expect("clang oracle line");
    let wrong_path_line = format!("clang: /opt/wrap/other-clang++ ({exp_ver})");
    // G2 (kills R-basename): same basename `clang++-19` in another directory + real version.
    let decoy_same_basename = format!("clang: /opt/decoy/clang++-19 ({exp_ver})");
    // Kills R-dirname: same parent directory with another basename `clang-19` + real version.
    let other_basename_same_dir =
        format!("clang: {} ({exp_ver})", exp_dir.join("clang-19").display());
    let wrong_ver_line =
        format!("clang: {} (Debian clang version 18.1.8 (fake))", exp_path.display());
    let malformed_line = format!("clang: {}", exp_path.display());
    let dup_lines = format!("{good_line}\n{wrong_path_line}");

    let cases: &[(&str, &str, bool, &str)] = &[
        ("matching", &good_line, true, "ci: ok"),
        ("missing", "", false, "missing clang oracle line"),
        ("wrong-path", &wrong_path_line, false, "clang oracle mismatch"),
        ("decoy-same-basename", &decoy_same_basename, false, "clang oracle mismatch"),
        ("other-basename-same-dir", &other_basename_same_dir, false, "clang oracle mismatch"),
        ("wrong-ver", &wrong_ver_line, false, "clang oracle mismatch"),
        ("malformed", &malformed_line, false, "malformed clang oracle line"),
        ("duplicate", &dup_lines, false, "multiple clang oracle lines"),
    ];

    for step in ["transform", "clang-lint"] {
        for &(tag, emitted, want_ok, want_msg) in cases {
            let env = FakeEnv::new(&format!("wp246-f0-{step}-{tag}"), &[("alpha", "echo ok")]);
            env.f.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
            let emitted_esc = emitted.replace('\'', "'\\''");
            let fake_cargo = env.wrapped("");
            let fake_xtask = write_script(
                &env.f,
                "bin/xtask-oracle",
                &format!(
                    "if [ -n '{emitted_esc}' ]; then printf '%s\\n' '{emitted_esc}'; fi\nexit 0\n"
                ),
            );
            let opts = Options { steps: vec![step], keep_going: false, ..Options::default() };
            let step_env = env.step_env();
            let mut out = Vec::new();
            let ok = ci::run(
                &opts,
                env.f.root(),
                fake_cargo.as_os_str(),
                &fake_xtask,
                &step_env,
                &mut out,
            );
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
        let fake_cargo = env.wrapped("");
        let fake_xtask = write_script(
            &env.f,
            "bin/xtask-oracle-noclang",
            &format!("printf '%s\\n' '{good_esc}'\nexit 0\n"),
        );
        let opts = Options { steps: vec![step], keep_going: false, ..Options::default() };
        let empty_bin = env.f.path("empty-bin");
        std::fs::create_dir_all(&empty_bin).unwrap();
        let step_env = ci::StepEnv::isolated(Some(empty_bin.into_os_string()));
        let mut out = Vec::new();
        let ok =
            ci::run(&opts, env.f.root(), fake_cargo.as_os_str(), &fake_xtask, &step_env, &mut out);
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

/// WP-246 FR2 F0 & G1 (real cargo, scratch `CARGO_HOME` AND ancestor
/// `.cargo/config.toml`, kills M-P1, M-P2, M-P3):
/// - Every listed hazard var (`SLIP_CLANG`, `SLIP_CLANGXX`, `SLIP_BIN`,
///   `KILN_RESOURCE_DIR`, `CCC_OVERRIDE_OPTIONS`, `CPATH`, `KILN_DEFAULT_GCC`,
///   `SLIP_VERIFY_SEED`, sentinel), plain AND `force = true`, in `$CARGO_HOME/config.toml`
///   and ancestor `.cargo/config.toml`: `ci: FAILED (cargo-env)` naming the
///   variable, NO step runs.
/// - `CCC_OVERRIDE_OPTIONS="# +-E"` uses the reviewer's broken fixture (case D).
/// - Clean config gives `ci: ok`; `[env]` equal to a listed exported value gives
///   `ci: ok`; `[env] SSL_CERT_FILE` gives `ci: ok` (R3 pin).
/// - Bare `xtask` binary (not through cargo) with `[env]` sentinel OR with a
///   forced listed name of another value fails with `ci: FAILED (cargo-env)` (kills M-P2).
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "real-cargo [env] probe matrix across config levels and launch modes"
)]
fn wp246_f0_cargo_env_force_slip_clang_caught_by_gate() {
    // Put workspace inside `ancestor/repo` so we can test BOTH
    // `$CARGO_HOME/config.toml` AND an ancestor `ancestor/.cargo/config.toml`.
    let f = Fixture::empty("wp246-f0-cargo-env");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::create_dir_all(outer.join(".cargo")).unwrap();

    // Write minimal workspace inside `repo/`.
    let repo_write = |rel: &str, text: &str| {
        let p = repo.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&p, text).unwrap();
    };
    repo_write("Cargo.toml", "[workspace]\nmembers = [\"xtask\"]\nresolver = \"2\"\n");
    repo_write(".cargo/config.toml", "[alias]\nxtask = \"run --quiet --package xtask --\"\n");
    repo_write(
        "xtask/Cargo.toml",
        "[package]\nname = \"xtask\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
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
        "tests/transform/migrate/one/test.txt",
        "spec: namespace-migration §5.1\nrun: migrate --from legacy --to acme\n\
         state: verified\nxfail: fixture only\n",
    );
    repo_write("tests/transform/migrate/one/why.md", "WP-246 FR2 cargo-env fixture.\n");
    repo_write("tests/transform/migrate/one/expect.txt", "state verified\n");
    repo_write(
        "tests/transform/migrate/one/pre/a.cpp",
        "namespace legacy { int f() { return 1; } }\n",
    );
    let valid_post = "namespace acme { int f() { return 1; } }\n";
    let broken_post =
        "namespace acme { int f() { return 1; } }\nint zz_review_246b_broken = \"not an int\";\n";
    repo_write("tests/transform/migrate/one/post/a.cpp", valid_post);

    let real_cargo = ci::cargo();

    // Launch via `cargo xtask ci --step clang-lint` (normal developer path).
    let run_via_cargo = |extra_env: &[(&str, &str)]| {
        let mut cmd = Command::new(&real_cargo);
        cmd.args(["xtask", "ci", "--step", "clang-lint"])
            .current_dir(&repo)
            .env("CARGO", &real_cargo)
            .env("CARGO_HOME", &cargo_home)
            .env("CARGO_TARGET_DIR", &target_dir)
            .env("SLIP_TEST_ROOT", &outer)
            .env_remove("SLIP_BLESS")
            .env_remove("SLIP_CI_HOST_ROOT")
            .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
            .env_remove("RUSTFLAGS")
            .env_remove("MAKEFLAGS");
        for &(k, v) in extra_env {
            cmd.env(k, v);
        }
        cmd.output().unwrap()
    };

    // Launch as a bare `xtask` binary (not through cargo).
    let run_bare = |extra_env: &[(&str, &str)]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
        cmd.args(["ci", "--step", "clang-lint"])
            .current_dir(&repo)
            .env("CARGO", &real_cargo)
            .env("CARGO_MANIFEST_DIR", repo.join("xtask"))
            .env("CARGO_HOME", &cargo_home)
            .env("CARGO_TARGET_DIR", &target_dir)
            .env("SLIP_TEST_ROOT", &outer)
            .env_remove("SLIP_BLESS")
            .env_remove("SLIP_CI_HOST_ROOT")
            .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
            .env_remove("RUSTFLAGS")
            .env_remove("MAKEFLAGS");
        for &(k, v) in extra_env {
            cmd.env(k, v);
        }
        cmd.output().unwrap()
    };

    // 1. No `[env]` gives `ci: ok` (also pre-compiles the tiny proxy `xtask`).
    std::fs::write(cargo_home.join("config.toml"), "").unwrap();
    std::fs::write(outer.join(".cargo/config.toml"), "").unwrap();
    let ok_out = run_via_cargo(&[]);
    let ok_stdout = String::from_utf8_lossy(&ok_out.stdout);
    let ok_stderr = String::from_utf8_lossy(&ok_out.stderr);
    assert_eq!(ok_out.status.code(), Some(0), "clean run failed:\n{ok_stdout}\n{ok_stderr}");
    assert!(ok_stdout.contains("ci: ok\n"), "{ok_stdout}");

    // 2. Every variable in §4 row 2 — plain AND `force = true` — in `$CARGO_HOME/config.toml`.
    let vars: &[(&str, &str)] = &[
        ("SLIP_CLANG", "/opt/decoy-clang++"),
        ("SLIP_CLANGXX", "/opt/decoy-clang++"),
        ("SLIP_BIN", "/opt/decoy-slip"),
        ("KILN_RESOURCE_DIR", "/opt/decoy-res"),
        ("CCC_OVERRIDE_OPTIONS", "# +-E +-Wno-unused-command-line-argument"),
        ("CPATH", "/opt/decoy-inc"),
        ("KILN_DEFAULT_GCC", "/opt/decoy-gcc"),
        ("SLIP_VERIFY_SEED", "7"),
        ("ZZ_CARGO_ENV_SENTINEL", "1"),
    ];
    for &(name, val) in vars {
        // Case D: `CCC_OVERRIDE_OPTIONS` uses the reviewer's broken fixture.
        if name == "CCC_OVERRIDE_OPTIONS" {
            repo_write("tests/transform/migrate/one/post/a.cpp", broken_post);
        }
        for (mode, cfg) in [
            ("plain", format!("[env]\n{name} = \"{val}\"\n")),
            ("force", format!("[env]\n{name} = {{ value = \"{val}\", force = true }}\n")),
        ] {
            std::fs::write(cargo_home.join("config.toml"), &cfg).unwrap();
            let out = run_via_cargo(&[]);
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert_eq!(
                out.status.code(),
                Some(1),
                "CARGO_HOME/{name}/{mode} must fail:\nstdout:\n{stdout}\nstderr:\n{stderr}"
            );
            let want_line = format!(
                "ci: cargo adds {name} to what it runs (an [env] entry of a cargo \
                 configuration file); the gate runs only in its own environment: remove the entry"
            );
            assert!(stdout.contains(&want_line), "CARGO_HOME/{name}/{mode}:\n{stdout}");
            assert!(
                stdout.contains("ci: FAILED (cargo-env)\n"),
                "CARGO_HOME/{name}/{mode}:\n{stdout}"
            );
            assert!(
                !stdout.contains("==> "),
                "CARGO_HOME/{name}/{mode}: no step may run:\n{stdout}"
            );
        }
        if name == "CCC_OVERRIDE_OPTIONS" {
            repo_write("tests/transform/migrate/one/post/a.cpp", valid_post);
        }
    }
    std::fs::write(cargo_home.join("config.toml"), "").unwrap();

    // 3. Ancestor `.cargo/config.toml` (`outer/.cargo/config.toml`) — plain AND `force = true`.
    for (mode, cfg) in [
        ("plain", "[env]\nSLIP_CLANG = \"/opt/ancestor-clang++\"\n".to_owned()),
        ("force", "[env]\nCCC_OVERRIDE_OPTIONS = { value = \"# +-E\", force = true }\n".to_owned()),
    ] {
        let name = if mode == "plain" { "SLIP_CLANG" } else { "CCC_OVERRIDE_OPTIONS" };
        std::fs::write(outer.join(".cargo/config.toml"), &cfg).unwrap();
        let out = run_via_cargo(&[]);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "ancestor/{mode}:\n{stdout}");
        assert!(stdout.contains(&format!("ci: cargo adds {name} ")), "ancestor/{mode}:\n{stdout}");
        assert!(stdout.contains("ci: FAILED (cargo-env)\n"), "ancestor/{mode}:\n{stdout}");
        assert!(!stdout.contains("==> "), "ancestor/{mode}: no step may run:\n{stdout}");
    }
    std::fs::write(outer.join(".cargo/config.toml"), "").unwrap();

    // 4. `[env]` entry equal to a listed exported value gives `ci: ok`.
    std::fs::write(cargo_home.join("config.toml"), "[env]\nRUSTFLAGS = \"-C debuginfo=1\"\n")
        .unwrap();
    let eq_out = run_via_cargo(&[("RUSTFLAGS", "-C debuginfo=1")]);
    let eq_stdout = String::from_utf8_lossy(&eq_out.stdout);
    assert_eq!(eq_out.status.code(), Some(0), "equal listed [env] must pass:\n{eq_stdout}");
    assert!(eq_stdout.contains("ci: ok\n"), "{eq_stdout}");

    // 5. R3 residue pin: `[env] SSL_CERT_FILE` is exempt and gives `ci: ok`.
    std::fs::write(
        cargo_home.join("config.toml"),
        "[env]\nSSL_CERT_FILE = \"/etc/ssl/certs/ca-certificates.crt\"\n",
    )
    .unwrap();
    let r3_out = run_via_cargo(&[]);
    let r3_stdout = String::from_utf8_lossy(&r3_out.stdout);
    assert_eq!(r3_out.status.code(), Some(0), "R3 SSL_CERT_FILE must pass:\n{r3_stdout}");
    assert!(r3_stdout.contains("ci: ok\n"), "{r3_stdout}");

    // 6. Bare `xtask` binary (NOT through cargo) with `[env]` sentinel fails with `cargo-env`.
    std::fs::write(cargo_home.join("config.toml"), "[env]\nZZ_BARE_SENTINEL = \"1\"\n").unwrap();
    let bare_out = run_bare(&[]);
    let bare_stdout = String::from_utf8_lossy(&bare_out.stdout);
    assert_eq!(bare_out.status.code(), Some(1), "bare binary sentinel must fail:\n{bare_stdout}");
    assert!(bare_stdout.contains("ci: cargo adds ZZ_BARE_SENTINEL "), "{bare_stdout}");
    assert!(bare_stdout.contains("ci: FAILED (cargo-env)\n"), "{bare_stdout}");

    // 7. Bare `xtask` binary with a FORCED listed name of ANOTHER value fails with `cargo-env`
    //    (kills mutant M-P2: probe comparing names only instead of name + value!).
    std::fs::write(
        cargo_home.join("config.toml"),
        "[env]\nRUSTFLAGS = { value = \"-C debuginfo=2\", force = true }\n",
    )
    .unwrap();
    let bare_forced = run_bare(&[("RUSTFLAGS", "-C debuginfo=1")]);
    let bare_forced_stdout = String::from_utf8_lossy(&bare_forced.stdout);
    assert_eq!(
        bare_forced.status.code(),
        Some(1),
        "bare binary with forced listed var of another value must fail:\n{bare_forced_stdout}"
    );
    assert!(bare_forced_stdout.contains("ci: cargo adds RUSTFLAGS "), "{bare_forced_stdout}");
    assert!(bare_forced_stdout.contains("ci: FAILED (cargo-env)\n"), "{bare_forced_stdout}");
}

/// WP-246 FR2 G3 & R1 (Design 246r §3 & §4, kills M-H1 & M-H2):
/// - A forwarding wrapper `clang++-19` earlier on `PATH` that prints the real
///   `--version` is recorded in `clang++-19.path=` and gives `ci: ok` (R1 pin).
/// - A symlinked directory on `PATH` records the canonical parent directory
///   with the file name kept (kills M-H2).
/// - Case C (real cargo `[env] PATH = { value = "<wrapdir>:<PATH>", force = true }`)
///   gives `ci: ok` with `clang++-19.path=<wrapdir>/clang++-19` on `host:`.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "tests wrapper, symlinked PATH dir, and cargo [env] forced PATH"
)]
fn wp246_g3_host_line_names_the_resolved_clang_paths() {
    let host_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let real_info = ci::probe_host(Path::new("/"), &host_env);
    let real_clangpp = real_info.clang_pp_19_path.as_ref().expect("real clang++-19");
    let real_clangc = real_info.clang_19_path.as_ref().expect("real clang-19");

    let f = Fixture::empty("wp246-g3-paths");
    let root = f.root().canonicalize().unwrap();
    let target_dir = root.join("target");
    let cargo_home = root.join("cargo_home");
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&cargo_home).unwrap();
    write_minimal_clang_lint_workspace(&f);

    // Forwarding wrappers in `real_wrap/` with real `--version`.
    let wrap_pp = write_script(
        &f,
        "real_wrap/clang++-19",
        &format!("exec '{}' \"$@\"\n", real_clangpp.display()),
    );
    let wrap_c = write_script(
        &f,
        "real_wrap/clang-19",
        &format!("exec '{}' \"$@\"\n", real_clangc.display()),
    );
    let wrap_dir = root.join("real_wrap");
    let wrap_pp_canon = wrap_dir.join("clang++-19");
    let wrap_c_canon = wrap_dir.join("clang-19");
    let _ = (wrap_pp, wrap_c);

    // Symlinked directory `sym_wrap -> real_wrap` (kills M-H2: uncanonicalized lookup).
    let sym_dir = root.join("sym_wrap");
    std::os::unix::fs::symlink(&wrap_dir, &sym_dir).unwrap();

    let sys_path = std::env::var_os("PATH").unwrap_or_default();
    let sym_path = std::env::join_paths(
        std::iter::once(sym_dir.clone()).chain(std::env::split_paths(&sys_path)),
    )
    .unwrap();
    let sym_env = ci::StepEnv::isolated(Some(sym_path));
    let sym_info = ci::probe_host(&root, &sym_env);
    let sym_line = ci::format_host_line(&sym_info);
    let parsed_sym = ci::parse_host_line(&sym_line).expect("parse sym host line");
    let get_field = |fields: &[(String, String)], key: &str| -> Option<String> {
        fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    };
    assert_eq!(
        get_field(&parsed_sym, "clang++-19.path").as_deref(),
        Some(wrap_pp_canon.to_str().unwrap()),
        "symlinked PATH dir must canonicalize parent for clang++-19.path:\n{sym_line}"
    );
    assert_eq!(
        get_field(&parsed_sym, "clang-19.path").as_deref(),
        Some(wrap_c_canon.to_str().unwrap()),
        "symlinked PATH dir must canonicalize parent for clang-19.path:\n{sym_line}"
    );

    // 1. Wrapper earlier on shell PATH -> `ci: ok` (R1) with wrapper path on `host:`.
    let wrap_path = std::env::join_paths(
        std::iter::once(wrap_dir.clone()).chain(std::env::split_paths(&sys_path)),
    )
    .unwrap();
    let real_cargo = ci::cargo();
    std::fs::write(cargo_home.join("config.toml"), "").unwrap();
    let out_shell = Command::new(&real_cargo)
        .args(["xtask", "ci", "--step", "clang-lint"])
        .current_dir(&root)
        .env("PATH", &wrap_path)
        .env("CARGO", &real_cargo)
        .env("CARGO_HOME", &cargo_home)
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("SLIP_TEST_ROOT", &root)
        .env_remove("SLIP_BLESS")
        .env_remove("SLIP_CI_HOST_ROOT")
        .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
        .env_remove("MAKEFLAGS")
        .output()
        .unwrap();
    let stdout_shell = String::from_utf8_lossy(&out_shell.stdout);
    let stderr_shell = String::from_utf8_lossy(&out_shell.stderr);
    assert_eq!(
        out_shell.status.code(),
        Some(0),
        "R1 wrapper on PATH must pass:\nstdout:\n{stdout_shell}\nstderr:\n{stderr_shell}"
    );
    assert!(stdout_shell.contains("ci: ok\n"), "{stdout_shell}");
    let host_shell = stdout_shell.lines().next().unwrap_or("");
    let fields_shell = ci::parse_host_line(host_shell).expect("parse host line");
    assert_eq!(
        get_field(&fields_shell, "clang++-19.path").as_deref(),
        Some(wrap_pp_canon.to_str().unwrap()),
        "host line must record wrapper path:\n{host_shell}"
    );

    // 2. Case C: real cargo `[env] PATH = { value = "<wrapdir>:<PATH>", force = true }`
    //    when launched via `cargo xtask ci`: `ci: ok` AND `clang++-19.path` names wrapper!
    let forced_path_str = wrap_path.to_string_lossy();
    std::fs::write(
        cargo_home.join("config.toml"),
        format!(
            "[env]\nPATH = {{ value = \"{}\", force = true }}\n",
            json_escape(&forced_path_str)
        ),
    )
    .unwrap();
    let out_c = Command::new(&real_cargo)
        .args(["xtask", "ci", "--step", "clang-lint"])
        .current_dir(&root)
        .env("CARGO", &real_cargo)
        .env("CARGO_HOME", &cargo_home)
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("SLIP_TEST_ROOT", &root)
        .env_remove("SLIP_BLESS")
        .env_remove("SLIP_CI_HOST_ROOT")
        .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
        .env_remove("MAKEFLAGS")
        .output()
        .unwrap();
    let stdout_c = String::from_utf8_lossy(&out_c.stdout);
    let stderr_c = String::from_utf8_lossy(&out_c.stderr);
    assert_eq!(
        out_c.status.code(),
        Some(0),
        "case C forced PATH via cargo xtask ci must pass and record wrapper:\n\
         stdout:\n{stdout_c}\nstderr:\n{stderr_c}"
    );
    assert!(stdout_c.contains("ci: ok\n"), "{stdout_c}");
    let host_c = stdout_c.lines().next().unwrap_or("");
    let fields_c = ci::parse_host_line(host_c).expect("parse case C host line");
    assert_eq!(
        get_field(&fields_c, "clang++-19.path").as_deref(),
        Some(wrap_pp_canon.to_str().unwrap()),
        "case C host line must record forced PATH wrapper:\n{host_c}"
    );
}

/// WP-246 FR2 G4 (Design 246r §4, reviewer probe renamed, kills M-E1 & M-E5d):
/// exported `KILN_DEFAULT_GCC` and `KILN_DEFAULT_LLVM_DIR` never reach
/// `cargo test --no-run`, `clippy`, `release`, or `test --doc` (neither
/// non-empty nor empty `""`).
#[test]
fn wp246_g4_kiln_default_gcc_never_reaches_the_build() {
    for (tag, val) in [("non-empty", "/opt/other-gcc/bin/g++"), ("empty", "")] {
        let env = FakeEnv::new(&format!("wp246-g4-{tag}"), &[("alpha", "echo ok")]);
        let build_log = env.f.path("build_seen.log");
        let cargo = write_cargo_script(
            &env.f,
            "bin/cargo-g4",
            &format!(
                "for v in KILN_DEFAULT_GCC KILN_DEFAULT_LLVM_DIR; do\n\
                   eval \"set=\\${{$v+x}}\"\n\
                   if [ -n \"$set\" ]; then echo \"LEAKED $v on $*\" >&2; exit 47; fi\n\
                 done\n\
                 echo \"$1 $2\" >> '{log}'\n\
                 if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
                 if [ \"$1\" = test ] && ( ( [ \"$2\" = --no-run ] && [ \"$3\" = --message-format=json-render-diagnostics ] ) || [ \"$2\" = --no-fail-fast ] ); then\n\
                   case \" $* \" in\n\
                     *\" -p slip_kiln \"*) cat '{kiln}' ;;\n\
                     *) cat '{test}' ;;\n\
                   esac\n\
                 fi\n\
                 exit 0\n",
                log = build_log.display(),
                meta = env.meta.display(),
                kiln = env.kiln_json.display(),
                test = env.test_json.display(),
            ),
        );
        let out = env
            .xtask_cmd(
                &["--step", "clippy", "--step", "test", "--step", "kiln", "--step", "release"],
                "",
            )
            .env("CARGO", &cargo)
            .env("KILN_DEFAULT_GCC", val)
            .env("KILN_DEFAULT_LLVM_DIR", val)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{tag}: KILN_DEFAULT_GCC/LLVM_DIR leaked into build:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        let logged = std::fs::read_to_string(&build_log).unwrap_or_default();
        for want in
            ["clippy --all-targets", "test --no-run", "test --no-fail-fast", "check --workspace"]
        {
            assert!(logged.contains(want), "{tag}: missing `{want}` in:\n{logged}");
        }
        assert!(
            stdout.contains(
                "ci: note: not in the gate environment: KILN_DEFAULT_GCC, KILN_DEFAULT_LLVM_DIR\n"
            ),
            "{tag}: missing note line:\n{stdout}"
        );
    }
}

/// WP-246 FR2 G5 (Design 246r §4, reviewer probe renamed, kills M-E2 & M-E5e):
/// exported `SLIP_VERIFY_SEED` and `SLIP_REDUCE_SEED` never reach `test` or
/// `kiln` test binaries (neither non-empty nor empty `""`).
#[test]
fn wp246_g5_seeds_never_reach_test_binaries() {
    let check_seeds = "\
        for v in SLIP_VERIFY_SEED SLIP_REDUCE_SEED; do\n\
          eval \"set=\\${$v+x}\"\n\
          if [ -n \"$set\" ]; then echo \"LEAKED $v\" >&2; exit 48; fi\n\
        done\n";
    for (tag, val) in [("non-empty", "7"), ("empty", "")] {
        let env = FakeEnv::new(&format!("wp246-g5-{tag}"), &[("alpha", check_seeds)]);
        let _ = write_script(
            &env.f,
            "bins/kiln_check",
            &format!(": > '{}/kiln_check'\n{check_seeds}", env.markers.display()),
        );
        let out = env
            .xtask_cmd(&["--step", "test", "--step", "kiln"], "")
            .env("SLIP_VERIFY_SEED", val)
            .env("SLIP_REDUCE_SEED", val)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{tag}: seed variable reached test binary:\n{stdout}"
        );
        assert!(env.markers.join("alpha").is_file(), "{tag}: alpha did not run");
        assert!(env.markers.join("kiln_check").is_file(), "{tag}: kiln_check did not run");
        assert!(
            stdout.contains(
                "ci: note: not in the gate environment: SLIP_REDUCE_SEED, SLIP_VERIFY_SEED\n"
            ),
            "{tag}: note must list seeds sorted:\n{stdout}"
        );
    }
}

/// WP-246 FR2 N (Design 246r §3 & §4, kills M-H3): `host:` line values
/// containing `; `, `"`, `\`, a newline, leading/trailing space, control chars,
/// or non-UTF-8 bytes are quoted as Rust debug strings, keep `host:` on a
/// single line, and round-trip cleanly through `ci::parse_host_line`.
#[test]
fn wp246_host_line_values_are_quoted_and_parse_back() {
    use std::os::unix::ffi::OsStringExt as _;

    let base_info = ci::HostInfo {
        rustc: Some("rustc 1.95.0 (59807616e 2026-04-14)".into()),
        clang_pp_19: Some("Debian clang version 19.1.7 (3+b1)".into()),
        clang_pp_19_path: Some(PathBuf::from("/usr/bin/clang++-19")),
        clang_19: Some("Debian clang version 19.1.7 (3+b1)".into()),
        clang_19_path: Some(PathBuf::from("/usr/bin/clang-19")),
        libcxx_19: Some("19.1.7".into()),
        libstdcxx: Some("14".into()),
        kiln_pin: Some("ad39b2f43".into()),
        host_root: None,
    };

    let cases: Vec<(&str, OsString, String, bool)> = vec![
        ("semicolon-space", OsString::from("/a; b=c"), "/a; b=c".into(), true),
        ("double-quote", OsString::from("/a\"b"), "/a\"b".into(), true),
        ("backslash", OsString::from("/a\\b"), "/a\\b".into(), true),
        ("newline", OsString::from("/a\nb"), "/a\nb".into(), true),
        ("leading-space", OsString::from(" /a"), " /a".into(), true),
        ("trailing-space", OsString::from("/a "), "/a ".into(), true),
        ("tab-control", OsString::from("/a\tb"), "/a\tb".into(), true),
        ("single-quote-and-semi", OsString::from("/a'b; c"), "/a'b; c".into(), true),
        ("non-utf8", OsString::from_vec(b"/a/\xff/b".to_vec()), "/a/\u{fffd}/b".into(), true),
        ("plain-bare", OsString::from("/opt/sysroot"), "/opt/sysroot".into(), false),
    ];

    for (tag, raw_root, expected_val, must_quote) in cases {
        let mut info = base_info.clone();
        info.host_root = Some(PathBuf::from(&raw_root));
        let line = ci::format_host_line(&info);
        assert_eq!(line.lines().count(), 1, "{tag}: host line must stay a single line: {line:?}");
        assert!(!line.contains('\n') && !line.contains('\r'), "{tag}: raw newline in {line:?}");
        let tail = line.rsplit_once("; host_root=").expect("host_root field").1;
        assert_eq!(
            tail.starts_with('"') && tail.ends_with('"'),
            must_quote,
            "{tag}: quoting mismatch on `{tail}` in {line}"
        );
        let parsed = ci::parse_host_line(&line)
            .unwrap_or_else(|e| panic!("{tag}: parse_host_line failed on `{line}`: {e}"));
        assert_eq!(parsed.len(), 9, "{tag}: expected 9 fields, got {parsed:?}");
        assert_eq!(parsed[8], ("host_root".to_owned(), expected_val), "{tag}: round-trip mismatch");
        assert_eq!(parsed[0], ("rustc".to_owned(), base_info.rustc.clone().unwrap()));
        assert_eq!(parsed[2], ("clang++-19.path".to_owned(), "/usr/bin/clang++-19".to_owned()));
        assert_eq!(parsed[4], ("clang-19.path".to_owned(), "/usr/bin/clang-19".to_owned()));
    }

    // Also verify malformed host lines are rejected.
    for bad in [
        "",
        "not-host: a=b",
        "host: ",
        "host: a=b\nc=d",
        "host: a=\"unterminated",
        "host: a=b; ",
        "host: a=b; c",
    ] {
        assert!(ci::parse_host_line(bad).is_err(), "expected error on {bad:?}");
    }
}

/// WP-246 FR2 F1 (Design 246r §4, replaces `…_refused_at_entry`, kills M-E2 &
/// M-E5f): all five non-bless FR1 narrowing/verdict-softening variables
/// (`SLIP_P1_LIST`, `SLIP_CASE`, `SLIP_PITFALLS_ONLY`, `WP172_INSPECT_ITEM9`,
/// `SLIP_WP086_DUMP_LIMIT`), set to `"1"` and to `""`, produce `ci: ok`, reach
/// NO test binary or cargo command, and the `ci: note:` line names the `SLIP_*`
/// ones (and NOT `WP172_INSPECT_ITEM9`). `SLIP_BLESS` remains refused in
/// `wp090_the_gate_never_blesses`.
#[test]
fn wp246_f1_verdict_and_narrowing_vars_never_reach_test_binaries() {
    let vars = [
        "SLIP_P1_LIST",
        "SLIP_CASE",
        "SLIP_PITFALLS_ONLY",
        "WP172_INSPECT_ITEM9",
        "SLIP_WP086_DUMP_LIMIT",
    ];
    let check_absent = "\
        for v in SLIP_P1_LIST SLIP_CASE SLIP_PITFALLS_ONLY WP172_INSPECT_ITEM9 SLIP_WP086_DUMP_LIMIT; do\n\
          eval \"set=\\${$v+x}\"\n\
          if [ -n \"$set\" ]; then echo \"LEAKED $v\" >&2; exit 49; fi\n\
        done\n";
    for value in ["1", ""] {
        let env = FakeEnv::new(&format!("wp246-f1-{value}"), &[("alpha", check_absent)]);
        let _ = write_script(
            &env.f,
            "bins/kiln_check",
            &format!(": > '{}/kiln_check'\n{check_absent}", env.markers.display()),
        );
        let mut cmd = env.xtask_cmd(&["--step", "test", "--step", "kiln"], "");
        for v in vars {
            cmd.env(v, value);
        }
        let out = cmd.output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            out.status.code(),
            Some(0),
            "value={value:?}: F1 vars must be excluded cleanly and pass:\n{stdout}"
        );
        assert!(stdout.contains("ci: ok\n"), "{stdout}");
        assert!(env.markers.join("alpha").is_file(), "alpha did not run");
        assert!(env.markers.join("kiln_check").is_file(), "kiln_check did not run");
        assert!(
            stdout.contains(
                "ci: note: not in the gate environment: \
                 SLIP_CASE, SLIP_P1_LIST, SLIP_PITFALLS_ONLY, SLIP_WP086_DUMP_LIMIT\n"
            ),
            "value={value:?}: note line must list only SLIP_* vars sorted:\n{stdout}"
        );
    }
}

/// WP-246 FR2 follow-ups (Design 246r §4, kills M-E5g):
/// - `host:` line records `host_root=<path>` when `SLIP_CI_HOST_ROOT` != `/`
///   and omits `host_root=` for default `/`.
/// - Exported `CPATH`, `CPLUS_INCLUDE_PATH`, `C_INCLUDE_PATH` (non-empty and
///   empty `""`) are NOT on the `host:` line and reach NO child (cargo or test
///   binaries).
#[test]
fn wp246_host_line_records_non_default_host_root_and_no_include_env() {
    let f = Fixture::empty("wp246-host-line");

    // 1. Default `/` -> omits `host_root=`.
    let clean_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let clean_line = ci::format_host_line(&ci::probe_host(f.root(), &clean_env));
    for absent in ["host_root=", "CPATH=", "CPLUS_INCLUDE_PATH=", "C_INCLUDE_PATH="] {
        assert!(!clean_line.contains(absent), "clean host line must omit {absent}: {clean_line}");
    }

    // 2. Explicit `host_root = "/"` omits `host_root=`; non-`/` includes it.
    let mut slash_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    slash_env.host_root = PathBuf::from("/");
    let slash_line = ci::format_host_line(&ci::probe_host(f.root(), &slash_env));
    assert!(!slash_line.contains("host_root="), "{slash_line}");

    let mut custom_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    custom_env.host_root = PathBuf::from("/fake/sysroot");
    let custom_line = ci::format_host_line(&ci::probe_host(f.root(), &custom_env));
    assert!(custom_line.ends_with("; host_root=/fake/sysroot"), "{custom_line}");

    // 3. Exported `CPATH`, `CPLUS_INCLUDE_PATH`, `C_INCLUDE_PATH` (non-empty
    //    AND empty) are absent from `host:` AND reach NO cargo command or test binary.
    let check_no_inc = "\
        for v in CPATH CPLUS_INCLUDE_PATH C_INCLUDE_PATH; do\n\
          eval \"set=\\${$v+x}\"\n\
          if [ -n \"$set\" ]; then echo \"LEAKED $v\" >&2; exit 50; fi\n\
        done\n";
    for (tag, val) in [("non-empty", "/opt/inc"), ("empty", "")] {
        let env = FakeEnv::new(&format!("wp246-no-inc-{tag}"), &[("alpha", check_no_inc)]);
        let cargo = write_cargo_script(
            &env.f,
            "bin/cargo-no-inc",
            &format!(
                "{check_no_inc}\
                 if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
                 if [ \"$1\" = test ] && ( ( [ \"$2\" = --no-run ] && [ \"$3\" = --message-format=json-render-diagnostics ] ) || [ \"$2\" = --no-fail-fast ] ); then cat '{test}'; exit 0; fi\n\
                 exit 0\n",
                meta = env.meta.display(),
                test = env.test_json.display(),
            ),
        );
        let host = FakeHost::complete(&format!("wp246-no-inc-host-{tag}"));
        let out = env
            .xtask_cmd(&["--step", "test"], "")
            .env("CARGO", &cargo)
            .env(ci::HOST_ROOT_ENV, &host.host_root)
            .env("CPATH", val)
            .env("CPLUS_INCLUDE_PATH", val)
            .env("C_INCLUDE_PATH", val)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{tag}: include var leaked:\n{stdout}");
        let first = stdout.lines().next().unwrap_or("");
        assert!(
            first.ends_with(&format!("; host_root={}", host.host_root.display())),
            "{tag}: expected host_root tail:\n{first}"
        );
        for absent in ["CPATH=", "CPLUS_INCLUDE_PATH=", "C_INCLUDE_PATH="] {
            assert!(!first.contains(absent), "{tag}: host line must not record {absent}:\n{first}");
        }
    }
}

/// WP-246 FR2 R2 pin (Design 246r §1 & §4): exported `RUSTFLAGS` and
/// `CARGO_PROFILE_DEV_DEBUG` reach every cargo command unchanged and are NOT
/// on the `host:` line.
#[test]
fn wp246_residue_cargo_configuration_passes_through() {
    let env = FakeEnv::new("wp246-r2-cargo-cfg", &[("alpha", "echo ok")]);
    let seen = env.f.path("r2.log");
    let cargo = write_cargo_script(
        &env.f,
        "bin/cargo-r2",
        &format!(
            "echo \"$1 RUSTFLAGS=${{RUSTFLAGS-unset}} DEV_DEBUG=${{CARGO_PROFILE_DEV_DEBUG-unset}}\" >> '{seen}'\n\
             if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
             if [ \"$1\" = test ] && ( ( [ \"$2\" = --no-run ] && [ \"$3\" = --message-format=json-render-diagnostics ] ) || [ \"$2\" = --no-fail-fast ] ); then cat '{test}'; exit 0; fi\n\
             exit 0\n",
            seen = seen.display(),
            meta = env.meta.display(),
            test = env.test_json.display(),
        ),
    );
    let out = env
        .xtask_cmd(
            &["--step", "fmt", "--step", "clippy", "--step", "test", "--step", "release"],
            "",
        )
        .env("CARGO", &cargo)
        .env("RUSTFLAGS", "-C target-cpu=native")
        .env("CARGO_PROFILE_DEV_DEBUG", "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let host = stdout.lines().next().unwrap_or("");
    assert!(!host.contains("RUSTFLAGS") && !host.contains("CARGO_PROFILE_DEV_DEBUG"), "{host}");
    let logged = std::fs::read_to_string(&seen).unwrap_or_default();
    assert!(!logged.is_empty());
    for line in logged.lines() {
        assert!(
            line.ends_with("RUSTFLAGS=-C target-cpu=native DEV_DEBUG=1"),
            "R2 cargo config did not pass through: {line}"
        );
    }
}

/// WP-246 FR2 own variant probe class 1: one unlisted variable per reader
/// category in the workspace sweep table (diagnostic, corpus/`#[ignore]`,
/// Kiln front-end/codegen, C/C++ driver, locale/loader) never reaches any
/// cargo command, directly spawned `xtask`, or test binary.
#[test]
fn wp246_variant_one_unlisted_var_per_sweep_reader() {
    let per_reader: &[(&str, &str)] = &[
        ("SLIP_DIGEST_DUMP", "1"),
        ("SLIP_PITFALLS_KEEP", "1"),
        ("SLIP_RANGES_DETAIL", "1"),
        ("SLIP_TRACE_OUTSIDE", "1"),
        ("SLIP_WP086_TRACE", "1"),
        ("SLIP_WP086_CONFORMANCE", "1"),
        ("SLIP_CORPUS_DIR", "/opt/corpus"),
        ("SLIP_WP084_LLVM", "/opt/llvm"),
        ("SLIP_NAMES_CASES", "1"),
        ("SLIP_RESOURCE_DIR", "/opt/res"),
        ("KILN_VERIFY_SUBST_FAILED", "1"),
        ("KILN_FN_NAMES_VERIFY", "1"),
        ("KILN_REPRODUCIBLE_TIME", "1"),
        ("KILN_LLVM_DIR", "/opt/llvm"),
        ("SOURCE_DATE_EPOCH", "1700000000"),
        ("CC", "/opt/fake-cc"),
        ("CXX", "/opt/fake-cxx"),
        ("SDKROOT", "/opt/fake-sdk"),
        ("LD_PRELOAD", "/opt/fake.so"),
        ("LANG", "C.UTF-8"),
        ("LC_ALL", "C.UTF-8"),
    ];
    let var_list: String = per_reader.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(" ");
    let check_script = format!(
        "for v in {var_list}; do\n\
           eval \"set=\\${{$v+x}}\"\n\
           if [ -n \"$set\" ]; then echo \"LEAKED $v\" >&2; exit 51; fi\n\
         done\n"
    );
    let env = FakeEnv::new("wp246-v1-sweep", &[("alpha", &check_script)]);
    let cargo = write_cargo_script(
        &env.f,
        "bin/cargo-v1",
        &format!(
            "{check_script}\
             if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
             if [ \"$1\" = test ] && ( ( [ \"$2\" = --no-run ] && [ \"$3\" = --message-format=json-render-diagnostics ] ) || [ \"$2\" = --no-fail-fast ] ); then cat '{test}'; exit 0; fi\n\
             exit 0\n",
            meta = env.meta.display(),
            test = env.test_json.display(),
        ),
    );
    let mut cmd = env.xtask_cmd(&["--step", "fmt", "--step", "test"], "");
    cmd.env("CARGO", &cargo);
    for &(k, v) in per_reader {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "sweep var leaked:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(env.markers.join("alpha").is_file(), "alpha did not run");
    // Every `SLIP_*` and `KILN_*` name from the sweep appears on the note line.
    let note = stdout
        .lines()
        .find(|l| l.starts_with("ci: note: not in the gate environment: "))
        .expect("missing note line");
    for &(k, _) in per_reader {
        if k.starts_with("SLIP_") || k.starts_with("KILN_") {
            assert!(note.contains(k), "note line missing `{k}`: {note}");
        } else {
            assert!(!note.contains(k), "note line should not list non-SLIP/KILN `{k}`: {note}");
        }
    }
}

/// WP-246 FR2 own variant probe class 2: structural + dynamic check that EVERY
/// spawn site in `xtask/src/ci.rs` and `xtask/src/test_runner.rs` routes
/// through the single allow-listed constructor (`test_runner::command_with_env`)
/// with zero bypasses, including when a target runner wraps test binaries.
#[test]
fn wp246_variant_single_command_constructor_no_bypass() {
    // 1. Structural check: across `ci.rs` and `test_runner.rs`, `Command::new`
    //    appears ONCE (inside `test_runner::command_with_env`), never elsewhere.
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ci_src = std::fs::read_to_string(manifest_dir.join("src/ci.rs")).unwrap();
    let tr_src = std::fs::read_to_string(manifest_dir.join("src/test_runner.rs")).unwrap();
    let ci_cmd_news: Vec<_> = ci_src
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim_start().starts_with("//") && l.contains("Command::new"))
        .collect();
    assert!(
        ci_cmd_news.is_empty(),
        "xtask/src/ci.rs must never call Command::new directly (use test_runner::command_with_env): {ci_cmd_news:?}"
    );
    let tr_cmd_news: Vec<_> = tr_src
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim_start().starts_with("//") && l.contains("Command::new"))
        .collect();
    assert_eq!(
        tr_cmd_news.len(),
        1,
        "xtask/src/test_runner.rs must have exactly ONE Command::new (inside command_with_env): {tr_cmd_news:?}"
    );

    // 2. Dynamic check: target runner wrapper ALSO receives only the cleared
    //    gate environment (never an ambient unlisted variable).
    let host_triple = host_target_triple();
    let runner_var = test_runner::runner_env_var(&host_triple);
    let env = FakeEnv::new("wp246-v2-runner", &[("alpha", "echo ok")]);
    let runner_seen = env.f.path("runner.env");
    let runner = write_fake_cargo(
        &env.f,
        "bin/env-check-runner",
        &format!("dump_env={}\nexec_argv=1\n", runner_seen.display()),
    );
    let out = env
        .xtask_cmd(&["--step", "test"], "")
        .env(&runner_var, &runner)
        .env("ZZ_RUNNER_LEAK", "must-not-reach-runner")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let seen = ci::parse_nul_env(&std::fs::read(&runner_seen).unwrap()).unwrap();
    assert!(
        !seen.contains_key(std::ffi::OsStr::new("ZZ_RUNNER_LEAK")),
        "unlisted var leaked into target runner wrapper: {seen:?}"
    );
}

/// WP-246 FR2 own variant probe class 3: real cargo `[env]` at BOTH config
/// levels (`$CARGO_HOME/config.toml` AND ancestor `.cargo/config.toml`), plain
/// AND `force = true`, fails `ci: FAILED (cargo-env)` before builds (`--step test`)
/// AND doc tests (`cargo test --doc`) can run.
#[test]
#[allow(clippy::too_many_lines, reason = "real-cargo [env] matrix over builds and doc tests")]
fn wp246_variant_cargo_env_all_levels_builds_and_doctests() {
    let f = Fixture::empty("wp246-v3-builds-doctests");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::create_dir_all(outer.join(".cargo")).unwrap();

    let repo_write = |rel: &str, text: &str| {
        let p = repo.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&p, text).unwrap();
    };
    repo_write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"xtask\", \"tiny\"]\ndefault-members = [\"tiny\"]\nresolver = \"2\"\n",
    );
    repo_write(".cargo/config.toml", "[alias]\nxtask = \"run --quiet --package xtask --\"\n");
    repo_write(
        "xtask/Cargo.toml",
        "[package]\nname = \"xtask\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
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
    // Tiny crate with BOTH a unit test AND a doc test that fail if `KILN_DEFAULT_GCC`
    // or `ZZ_DOCTEST_INJECT` is seen at compile time or run time.
    repo_write(
        "tiny/Cargo.toml",
        "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    repo_write(
        "tiny/src/lib.rs",
        "/// ```\n\
         /// assert!(option_env!(\"KILN_DEFAULT_GCC\").is_none());\n\
         /// assert!(std::env::var_os(\"ZZ_DOCTEST_INJECT\").is_none());\n\
         /// assert_eq!(tiny::val(), 1);\n\
         /// ```\n\
         pub fn val() -> u32 {\n\
             assert!(option_env!(\"KILN_DEFAULT_GCC\").is_none());\n\
             1\n\
         }\n\
         #[test]\n\
         fn tiny_ok() {\n\
             assert_eq!(val(), 1);\n\
             assert!(std::env::var_os(\"ZZ_DOCTEST_INJECT\").is_none());\n\
         }\n",
    );

    let real_cargo = ci::cargo();
    let run_test_step = || {
        Command::new(&real_cargo)
            .args(["xtask", "ci", "--step", "test"])
            .current_dir(&repo)
            .env("CARGO", &real_cargo)
            .env("CARGO_HOME", &cargo_home)
            .env("CARGO_TARGET_DIR", &target_dir)
            .env("SLIP_TEST_ROOT", &outer)
            .env_remove("SLIP_BLESS")
            .env_remove("SLIP_CI_HOST_ROOT")
            .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
            .env_remove("MAKEFLAGS")
            .output()
            .unwrap()
    };

    // Baseline: clean configs -> build + test binary + doc test all pass (`ci: ok`).
    std::fs::write(cargo_home.join("config.toml"), "").unwrap();
    std::fs::write(outer.join(".cargo/config.toml"), "").unwrap();
    let ok_out = run_test_step();
    let ok_stdout = String::from_utf8_lossy(&ok_out.stdout);
    let ok_stderr = String::from_utf8_lossy(&ok_out.stderr);
    assert_eq!(ok_out.status.code(), Some(0), "baseline failed:\n{ok_stdout}\n{ok_stderr}");
    assert!(ok_stdout.contains("ci: ok\n"), "{ok_stdout}");

    // Both config levels (`CARGO_HOME` and ancestor `.cargo/config.toml`),
    // both plain and `force = true`, targeting compile-time (`KILN_DEFAULT_GCC`)
    // and doc-test runtime (`ZZ_DOCTEST_INJECT`): all caught before `==> test`.
    let configs: &[(&str, PathBuf, &str, &str)] = &[
        (
            "cargo-home-plain-build",
            cargo_home.join("config.toml"),
            "KILN_DEFAULT_GCC",
            "[env]\nKILN_DEFAULT_GCC = \"/opt/bad-gcc\"\n",
        ),
        (
            "cargo-home-force-doctest",
            cargo_home.join("config.toml"),
            "ZZ_DOCTEST_INJECT",
            "[env]\nZZ_DOCTEST_INJECT = { value = \"1\", force = true }\n",
        ),
        (
            "ancestor-plain-doctest",
            outer.join(".cargo/config.toml"),
            "ZZ_DOCTEST_INJECT",
            "[env]\nZZ_DOCTEST_INJECT = \"1\"\n",
        ),
        (
            "ancestor-force-build",
            outer.join(".cargo/config.toml"),
            "KILN_DEFAULT_GCC",
            "[env]\nKILN_DEFAULT_GCC = { value = \"/opt/bad-gcc\", force = true }\n",
        ),
    ];
    for (tag, cfg_path, var, body) in configs {
        std::fs::write(cargo_home.join("config.toml"), "").unwrap();
        std::fs::write(outer.join(".cargo/config.toml"), "").unwrap();
        std::fs::write(cfg_path, body).unwrap();
        let out = run_test_step();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{tag}: expected failure:\n{stdout}");
        assert!(stdout.contains(&format!("ci: cargo adds {var} ")), "{tag}:\n{stdout}");
        assert!(stdout.contains("ci: FAILED (cargo-env)\n"), "{tag}:\n{stdout}");
        assert!(!stdout.contains("==> test"), "{tag}: build/doctest must not run:\n{stdout}");
    }
}

/// Helper building a minimal real-cargo workspace (`xtask` proxy + `tiny`
/// test crate + `migrate` fixture) for FR3 real-cargo entry-probe tests.
fn write_fr3_real_cargo_workspace(repo: &Path) {
    let repo_write = |rel: &str, text: &str| {
        let p = repo.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&p, text).unwrap();
    };
    repo_write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"xtask\", \"tiny\"]\ndefault-members = [\"tiny\"]\nresolver = \"2\"\n",
    );
    repo_write(".cargo/config.toml", "[alias]\nxtask = \"run --quiet --package xtask --\"\n");
    repo_write(
        "xtask/Cargo.toml",
        "[package]\nname = \"xtask\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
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
        "tiny/Cargo.toml",
        "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    repo_write("tiny/src/lib.rs", "#[test]\nfn ok() { assert_eq!(1 + 1, 2); }\n");
    repo_write(
        "tests/transform/migrate/one/test.txt",
        "spec: namespace-migration §5.1\nrun: migrate --from legacy --to acme\n\
         state: verified\nxfail: fixture only\n",
    );
    repo_write("tests/transform/migrate/one/why.md", "WP-246 FR3 fixture.\n");
    repo_write("tests/transform/migrate/one/expect.txt", "state verified\n");
    repo_write(
        "tests/transform/migrate/one/pre/a.cpp",
        "namespace legacy { int f() { return 1; } }\n",
    );
    repo_write(
        "tests/transform/migrate/one/post/a.cpp",
        "namespace acme { int f() { return 1; } }\n",
    );
}

/// WP-246 FR3 H1 (kills mutant H1-M):
/// - Real cargo with a bash `CARGO_TARGET_<TRIPLE>_RUNNER` (`exec "$@"`, as
///   `scripts/env.sh` installs `scripts/capped-run.sh`) gives `ci: ok` (does
///   not fail on `PWD`/`SHLVL`), while `test` binaries STILL run through the
///   configured bash runner.
/// - A hostile bash runner that unsets an `[env]` variable CANNOT hide the
///   injection: `ci: FAILED (cargo-env)` still catches it before any step.
/// - Both `[target.<triple>]` (string and array forms) and `[target.'cfg(all())']`
///   runners in `.cargo/config.toml` are bypassed for `ci-env` identically.
#[test]
#[allow(clippy::too_many_lines, reason = "covers env and config.toml target runner shapes")]
fn wp246_fr3_h1_target_runner_bypassed_for_cargo_env_probe() {
    let f = Fixture::empty("wp246-fr3-h1-runner");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&cargo_home).unwrap();
    write_fr3_real_cargo_workspace(&repo);

    let triple = host_target_triple();
    let runner_var = test_runner::runner_env_var(&triple);
    let real_cargo = ci::cargo();

    // Bash runner exporting PWD/SHLVL (and logging when it wraps a test binary).
    let runner_log = outer.join("bash-runner.log");
    let bash_runner = outer.join("bash-runner.sh");
    std::fs::write(
        &bash_runner,
        format!(
            "#!/usr/bin/env bash\n[ \"$1\" = --probe ] && exit 0\necho \"$*\" >> '{}'\nexec \"$@\"\n",
            runner_log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&bash_runner, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&bash_runner);

    // Hostile bash runner that tries to hide `[env] ZZ_HIDDEN = "1"`.
    let hostile_runner = outer.join("hostile-runner.sh");
    std::fs::write(
        &hostile_runner,
        "#!/usr/bin/env bash\n[ \"$1\" = --probe ] && exit 0\nunset ZZ_HIDDEN\nexec \"$@\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&hostile_runner, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&hostile_runner);

    let run_ci = |steps: &[&str], env_runner: Option<&Path>| {
        let mut cmd = Command::new(&real_cargo);
        cmd.arg("xtask").arg("ci");
        for s in steps {
            cmd.args(["--step", s]);
        }
        cmd.current_dir(&repo)
            .env("CARGO", &real_cargo)
            .env("CARGO_HOME", &cargo_home)
            .env("CARGO_TARGET_DIR", &target_dir)
            .env("SLIP_TEST_ROOT", &outer)
            .env_remove("SLIP_BLESS")
            .env_remove("SLIP_CI_HOST_ROOT")
            .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
            .env_remove("MAKEFLAGS");
        for (k, _) in std::env::vars_os() {
            if let Some(ks) = k.to_str()
                && ks.starts_with("CARGO_TARGET_")
                && ks.ends_with("_RUNNER")
            {
                cmd.env_remove(&k);
            }
        }
        if let Some(r) = env_runner {
            cmd.env(&runner_var, r);
        }
        cmd.output().unwrap()
    };

    // 1. Clean bash runner via env -> `ci: ok` on `clang-lint` AND `test`, and
    //    `test` still runs its test binary through the bash runner.
    std::fs::write(cargo_home.join("config.toml"), "").unwrap();
    let out_lint = run_ci(&["clang-lint"], Some(&bash_runner));
    let stdout_lint = String::from_utf8_lossy(&out_lint.stdout);
    let stderr_lint = String::from_utf8_lossy(&out_lint.stderr);
    assert_eq!(
        out_lint.status.code(),
        Some(0),
        "bash runner must give ci: ok:\nstdout:\n{stdout_lint}\nstderr:\n{stderr_lint}"
    );
    assert!(stdout_lint.contains("ci: ok\n"), "{stdout_lint}");

    let _ = std::fs::remove_file(&runner_log);
    let out_test = run_ci(&["test"], Some(&bash_runner));
    let stdout_test = String::from_utf8_lossy(&out_test.stdout);
    let stderr_test = String::from_utf8_lossy(&out_test.stderr);
    assert_eq!(
        out_test.status.code(),
        Some(0),
        "bash runner on --step test must pass:\nstdout:\n{stdout_test}\nstderr:\n{stderr_test}"
    );
    assert!(stdout_test.contains("ci: ok\n"), "{stdout_test}");
    assert!(
        stdout_test.contains(&format!("runner={}", bash_runner.display())),
        "test step header must still name configured bash runner:\n{stdout_test}"
    );
    let logged = std::fs::read_to_string(&runner_log).unwrap_or_default();
    assert!(!logged.is_empty(), "bash runner must still wrap test binaries");

    // 2. Hostile env runner that unsets `[env] ZZ_HIDDEN` CANNOT hide it.
    std::fs::write(cargo_home.join("config.toml"), "[env]\nZZ_HIDDEN = \"1\"\n").unwrap();
    let out_hostile = run_ci(&["clang-lint"], Some(&hostile_runner));
    let stdout_hostile = String::from_utf8_lossy(&out_hostile.stdout);
    assert_eq!(
        out_hostile.status.code(),
        Some(1),
        "hostile runner must not hide [env]:\n{stdout_hostile}"
    );
    assert!(stdout_hostile.contains("ci: cargo adds ZZ_HIDDEN "), "{stdout_hostile}");
    assert!(stdout_hostile.contains("ci: FAILED (cargo-env)\n"), "{stdout_hostile}");
    assert!(!stdout_hostile.contains("==> "), "{stdout_hostile}");

    // 3. Config.toml target runner forms: string, array, and cfg(all()) — both
    //    clean (ci: ok) and hostile + [env] (FAILED cargo-env).
    let bash_esc = json_escape(&bash_runner.to_string_lossy());
    let hostile_esc = json_escape(&hostile_runner.to_string_lossy());
    let cfg_cases = [
        ("triple-string", format!("[target.{triple}]\nrunner = \"{bash_esc}\"\n")),
        ("triple-array", format!("[target.{triple}]\nrunner = [\"{bash_esc}\"]\n")),
        ("cfg-all-string", format!("[target.'cfg(all())']\nrunner = \"{bash_esc}\"\n")),
    ];
    for (tag, cfg) in cfg_cases {
        std::fs::write(cargo_home.join("config.toml"), &cfg).unwrap();
        let out = run_ci(&["clang-lint"], None);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{tag}: clean config runner must pass:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert!(stdout.contains("ci: ok\n"), "{tag}:\n{stdout}");
    }
    let hostile_cfg_cases = [
        (
            "hostile-triple-string",
            format!("[target.{triple}]\nrunner = \"{hostile_esc}\"\n[env]\nZZ_HIDDEN = \"1\"\n"),
        ),
        (
            "hostile-cfg-all",
            format!(
                "[target.'cfg(all())']\nrunner = [\"{hostile_esc}\"]\n[env]\nZZ_HIDDEN = \"1\"\n"
            ),
        ),
    ];
    for (tag, cfg) in hostile_cfg_cases {
        std::fs::write(cargo_home.join("config.toml"), &cfg).unwrap();
        let out = run_ci(&["clang-lint"], None);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{tag}: must still catch [env]:\n{stdout}");
        assert!(stdout.contains("ci: cargo adds ZZ_HIDDEN "), "{tag}:\n{stdout}");
        assert!(stdout.contains("ci: FAILED (cargo-env)\n"), "{tag}:\n{stdout}");
        assert!(!stdout.contains("==> "), "{tag}:\n{stdout}");
    }
}

/// WP-246 FR3 MF1 (kills mutant OM1):
/// - If `cargo run … ci-env` exits non-zero (even if stdout looks valid), the
///   gate fails with `ci: FAILED (cargo-env)` and runs NO step.
/// - Malformed or empty `ci-env` stdout (missing `=`, missing trailing NUL,
///   empty variable name, empty record, empty stdout) likewise fails with
///   `ci: FAILED (cargo-env)` and runs NO step.
/// - WP-256 MF-a (kills OM6, the mutant that drops `parse_nul_env`'s
///   trailing-NUL check): each case fails for its own reason, so the line
///   naming that reason is asserted; without the check the
///   `malformed-no-trailing-nul` case would still fail, but as "cargo adds
///   PATH".
#[test]
fn wp246_fr3_mf1_ci_env_nonzero_or_malformed_fails_cargo_env() {
    let cases: &[(&str, &str, &str)] = &[
        ("exit-1-empty", "ci_env_exit=1\n", "ci-env` failed ("),
        ("exit-1-matching-env", "ci_env_print_own_env=1\nci_env_exit=1\n", "ci-env` failed ("),
        (
            "malformed-no-eq",
            "ci_env_stdout=GARBAGE_WITHOUT_EQUALS\\0\n",
            "ci: malformed ci-env record (missing `=`): `GARBAGE_WITHOUT_EQUALS`\n",
        ),
        (
            "malformed-no-trailing-nul",
            "ci_env_stdout=PATH=/usr/bin\n",
            "ci: malformed ci-env output (missing trailing NUL terminator)\n",
        ),
        (
            "malformed-empty-name",
            "ci_env_stdout==value\\0\n",
            "ci: malformed ci-env record (empty variable name)\n",
        ),
        (
            "malformed-empty-record",
            "ci_env_stdout=PATH=/usr/bin\\0\\0\n",
            "ci: malformed ci-env record (empty record)\n",
        ),
        (
            "malformed-empty-stdout",
            "ci_env_stdout=\n",
            "ci: malformed ci-env output (empty environment)\n",
        ),
    ];
    // The parser itself, for the trailing NUL: a record cut short is refused,
    // whatever the cut form would compare as.
    let e = ci::parse_nul_env(b"PATH=/usr/bin").unwrap_err();
    assert!(e.contains("missing trailing NUL terminator"), "{e}");
    let e = ci::parse_nul_env(b"A=1\0B=2").unwrap_err();
    assert!(e.contains("missing trailing NUL terminator"), "{e}");
    for &(tag, cfg_extra, want) in cases {
        let env = FakeEnv::new(&format!("wp246-mf1-{tag}"), &[("alpha", "echo alpha-ok")]);
        let bad_cargo = write_fake_cargo(
            &env.f,
            "bin/bad-cargo",
            &format!(
                "{cfg_extra}exec={}\nenv.FAKE_CARGO_LOG={}\nenv.FAKE_CARGO_META={}\nenv.FAKE_CARGO_TEST_JSON={}\n",
                env.cargo.display(),
                env.log.display(),
                env.meta.display(),
                env.test_json.display(),
            ),
        );
        let out = env
            .xtask_cmd(&["--step", "fmt", "--step", "test"], "")
            .env("CARGO", &bad_cargo)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{tag}: must exit 1:\n{stdout}");
        assert!(
            stdout.contains("ci: FAILED (cargo-env)\n"),
            "{tag}: must print FAILED (cargo-env):\n{stdout}"
        );
        assert!(stdout.contains(want), "{tag}: must fail for its own reason `{want}`:\n{stdout}");
        assert!(!stdout.contains("ci: cargo adds "), "{tag}: not an injection:\n{stdout}");
        assert!(!stdout.contains("==> "), "{tag}: no step may run:\n{stdout}");
        assert!(
            !env.log.exists() || std::fs::read_to_string(&env.log).unwrap_or_default().is_empty(),
            "{tag}: cargo must not run any step command"
        );
        assert!(!env.markers.join("alpha").exists(), "{tag}: test binary must not run");
    }
}

/// WP-246 FR3 MF2 (kills mutant OM2): `[env] ZZ_EMPTY = ""` (plain and
/// `force = true`) fails `ci: FAILED (cargo-env)` and runs no step.
#[test]
fn wp246_fr3_mf2_empty_cargo_env_value_fails_cargo_env() {
    // Unit check on `find_cargo_env_injections`: empty value (new or overriding) is caught.
    let gate = vec![
        (OsString::from("PATH"), OsString::from("/usr/bin")),
        (OsString::from("RUSTFLAGS"), OsString::from("-C debuginfo=1")),
    ];
    let mut child = BTreeMap::new();
    child.insert(OsString::from("PATH"), OsString::from("/usr/bin"));
    child.insert(OsString::from("ZZ_EMPTY"), OsString::from(""));
    child.insert(OsString::from("RUSTFLAGS"), OsString::from(""));
    assert_eq!(
        ci::find_cargo_env_injections(&gate, &child),
        vec!["RUSTFLAGS".to_owned(), "ZZ_EMPTY".to_owned()]
    );

    // Real-cargo check: `[env] ZZ_EMPTY = ""` plain and `force = true`.
    let f = Fixture::empty("wp246-fr3-mf2-empty");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&cargo_home).unwrap();
    write_fr3_real_cargo_workspace(&repo);

    let real_cargo = ci::cargo();
    for (mode, cfg) in [
        ("plain", "[env]\nZZ_EMPTY = \"\"\n"),
        ("force", "[env]\nZZ_EMPTY = { value = \"\", force = true }\n"),
    ] {
        std::fs::write(cargo_home.join("config.toml"), cfg).unwrap();
        let out = Command::new(&real_cargo)
            .args(["xtask", "ci", "--step", "clang-lint"])
            .current_dir(&repo)
            .env("CARGO", &real_cargo)
            .env("CARGO_HOME", &cargo_home)
            .env("CARGO_TARGET_DIR", &target_dir)
            .env("SLIP_TEST_ROOT", &outer)
            .env_remove("SLIP_BLESS")
            .env_remove("SLIP_CI_HOST_ROOT")
            .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
            .env_remove("MAKEFLAGS")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "ZZ_EMPTY/{mode} must fail:\n{stdout}");
        assert!(stdout.contains("ci: cargo adds ZZ_EMPTY "), "ZZ_EMPTY/{mode}:\n{stdout}");
        assert!(stdout.contains("ci: FAILED (cargo-env)\n"), "ZZ_EMPTY/{mode}:\n{stdout}");
        assert!(!stdout.contains("==> "), "ZZ_EMPTY/{mode}: no step may run:\n{stdout}");
    }
}

/// WP-246 FR3 SF1 (Design 246r §2.3 `PATH` allowance, kills mutant SF1-M):
/// - Clean bare `xtask` binary run under rustup with a scratch `CARGO_HOME`
///   (whose `<CARGO_HOME>/bin` is NOT first on `PATH`) gives `ci: ok`.
/// - Unauthorized `PATH` mutation (prepended wrapper dir, `..` traversal under
///   `$RUSTUP_HOME/toolchains/`, appended entry, or modified entry) still
///   fails `ci: FAILED (cargo-env)` naming `PATH`.
#[test]
#[allow(clippy::too_many_lines, reason = "unit and real-cargo PATH allowance checks")]
fn wp246_fr3_sf1_rustup_path_prepend_allowance() {
    // 1. Unit checks on Design 246r §2.3's exact PATH allowance rule.
    let gate = vec![
        (OsString::from("HOME"), OsString::from("/opt/home")),
        (OsString::from("CARGO_HOME"), OsString::from("/opt/scratch-cargo")),
        (OsString::from("RUSTUP_HOME"), OsString::from("/opt/scratch-rustup")),
        (OsString::from("PATH"), OsString::from("/usr/local/bin:/usr/bin:/bin")),
    ];
    let check_path = |gate_env: &[(OsString, OsString)], child_path: &str| {
        let mut child = BTreeMap::new();
        for (k, v) in gate_env {
            child.insert(k.clone(), v.clone());
        }
        child.insert(OsString::from("PATH"), OsString::from(child_path));
        ci::find_cargo_env_injections(gate_env, &child)
    };
    // Allowed: leading $CARGO_HOME/bin and/or under $RUSTUP_HOME/toolchains/.
    assert!(check_path(&gate, "/opt/scratch-cargo/bin:/usr/local/bin:/usr/bin:/bin").is_empty());
    assert!(
        check_path(
            &gate,
            "/opt/scratch-rustup/toolchains/1.95.0-aarch64-unknown-linux-gnu/bin:/usr/local/bin:/usr/bin:/bin"
        )
        .is_empty()
    );
    assert!(
        check_path(
            &gate,
            "/opt/scratch-cargo/bin:/opt/scratch-rustup/toolchains/stable/bin:/usr/local/bin:/usr/bin:/bin"
        )
        .is_empty()
    );
    // Allowed when CARGO_HOME / RUSTUP_HOME unset: defaults under $HOME.
    let gate_home_only = vec![
        (OsString::from("HOME"), OsString::from("/opt/home")),
        (OsString::from("PATH"), OsString::from("/usr/bin:/bin")),
    ];
    assert!(check_path(&gate_home_only, "/opt/home/.cargo/bin:/usr/bin:/bin").is_empty());
    assert!(
        check_path(&gate_home_only, "/opt/home/.rustup/toolchains/stable/bin:/usr/bin:/bin")
            .is_empty()
    );
    // Rejected: unauthorized prepend, traversal, append, replacement.
    assert_eq!(check_path(&gate, "/opt/evil/bin:/usr/local/bin:/usr/bin:/bin"), vec!["PATH"]);
    assert_eq!(
        check_path(
            &gate,
            "/opt/scratch-rustup/toolchains/../../evil/bin:/usr/local/bin:/usr/bin:/bin"
        ),
        vec!["PATH"]
    );
    assert_eq!(
        check_path(&gate, "/usr/local/bin:/usr/bin:/bin:/opt/scratch-cargo/bin"),
        vec!["PATH"]
    );
    assert_eq!(check_path(&gate, "/opt/scratch-cargo/bin:/usr/bin:/bin"), vec!["PATH"]);

    // 2. Real rustup bare-binary integration test: scratch CARGO_HOME not on PATH.
    let f = Fixture::empty("wp246-fr3-sf1-bare-path");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("scratch-cargo-home");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&cargo_home).unwrap();
    write_fr3_real_cargo_workspace(&repo);
    std::fs::write(cargo_home.join("config.toml"), "").unwrap();

    let real_cargo = ci::cargo();
    // Clean bare binary run: scratch CARGO_HOME/bin is NOT on PATH -> rustup
    // prepends `<cargo_home>/bin` -> must pass with `ci: ok` (kills SF1-M).
    let ok_out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["ci", "--step", "clang-lint"])
        .current_dir(&repo)
        .env("CARGO", &real_cargo)
        .env("CARGO_MANIFEST_DIR", repo.join("xtask"))
        .env("CARGO_HOME", &cargo_home)
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("SLIP_TEST_ROOT", &outer)
        .env_remove("SLIP_BLESS")
        .env_remove("SLIP_CI_HOST_ROOT")
        .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
        .env_remove("MAKEFLAGS")
        .output()
        .unwrap();
    let ok_stdout = String::from_utf8_lossy(&ok_out.stdout);
    let ok_stderr = String::from_utf8_lossy(&ok_out.stderr);
    assert_eq!(
        ok_out.status.code(),
        Some(0),
        "clean bare-binary run with scratch CARGO_HOME must pass:\nstdout:\n{ok_stdout}\nstderr:\n{ok_stderr}"
    );
    assert!(ok_stdout.contains("ci: ok\n"), "{ok_stdout}");

    // Unauthorized `[env] PATH = { value = "<wrapdir>:<PATH>", force = true }`
    // on bare binary MUST still fail `cargo-env` naming `PATH`.
    let wrap_dir = outer.join("unauth-wrap");
    std::fs::create_dir_all(&wrap_dir).unwrap();
    let sys_path = std::env::var_os("PATH").unwrap_or_default();
    let forced_path =
        std::env::join_paths(std::iter::once(wrap_dir).chain(std::env::split_paths(&sys_path)))
            .unwrap();
    std::fs::write(
        cargo_home.join("config.toml"),
        format!(
            "[env]\nPATH = {{ value = \"{}\", force = true }}\n",
            json_escape(&forced_path.to_string_lossy())
        ),
    )
    .unwrap();
    let bad_out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["ci", "--step", "clang-lint"])
        .current_dir(&repo)
        .env("CARGO", &real_cargo)
        .env("CARGO_MANIFEST_DIR", repo.join("xtask"))
        .env("CARGO_HOME", &cargo_home)
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("SLIP_TEST_ROOT", &outer)
        .env_remove("SLIP_BLESS")
        .env_remove("SLIP_CI_HOST_ROOT")
        .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
        .env_remove("MAKEFLAGS")
        .output()
        .unwrap();
    let bad_stdout = String::from_utf8_lossy(&bad_out.stdout);
    assert_eq!(
        bad_out.status.code(),
        Some(1),
        "unauthorized forced PATH on bare binary must fail:\n{bad_stdout}"
    );
    assert!(bad_stdout.contains("ci: cargo adds PATH "), "{bad_stdout}");
    assert!(bad_stdout.contains("ci: FAILED (cargo-env)\n"), "{bad_stdout}");
    assert!(!bad_stdout.contains("==> "), "{bad_stdout}");
}

/// WP-246 FR3 residue pin for H4 (`docs/wp/WP-257.md`, `spec/harness.md` §2 (6)):
/// pins today's fixed-path probe behaviour: even when an `llvm-config` for a
/// different LLVM prefix (22.1.0, with libc++ 22.1.0) stands first on `PATH`
/// (which Kiln's toolchain selection picks ahead of `/usr/lib/llvm-19`),
/// `ci::probe_host` still reads `/usr/lib/llvm-19/include/c++/v1` under
/// `host_root` and prints `libc++=19.1.7`. WP-257 flips this pin.
#[test]
fn wp246_residue_host_libcxx_is_probed() {
    let host = FakeHost::complete("wp246-residue-libcxx");
    let fake_llvm22 = host.f.path("llvm-22");
    std::fs::create_dir_all(fake_llvm22.join("bin")).unwrap();
    std::fs::create_dir_all(fake_llvm22.join("include/c++/v1")).unwrap();
    std::fs::write(fake_llvm22.join("include/c++/v1/ranges"), "// ranges 22\n").unwrap();
    std::fs::write(fake_llvm22.join("include/c++/v1/__config"), "#define _LIBCPP_VERSION 220100\n")
        .unwrap();
    let _ = write_script(
        &host.f,
        "llvm-22/bin/llvm-config",
        &format!(
            "case \"$1\" in --version) echo 22.1.0;; --prefix) echo '{}';; *) exit 0;; esac\n",
            fake_llvm22.display()
        ),
    );
    let combined_path =
        std::env::join_paths([fake_llvm22.join("bin"), host.bin_dir.clone()]).unwrap();
    let mut step_env = host.step_env();
    step_env.set_gate_var("PATH", combined_path);

    let info = ci::probe_host(host.f.root(), &step_env);
    // Residue pin: `probe_host` ignores `llvm-config` (22.1.0) on PATH and
    // probes `<host_root>/usr/lib/llvm-19/include/c++/v1` instead.
    assert_eq!(info.libcxx_19.as_deref(), Some("19.1.7"));
    let line = ci::format_host_line(&info);
    assert!(line.contains("libc++=19.1.7"), "expected fixed-path probe on host line: {line}");
}

/// `cargo xtask ci --step <steps>…` (real cargo) in the WP-246 FR3 real-cargo
/// workspace `repo`, with a scratch `CARGO_HOME`, the given target directory,
/// and every caller `CARGO_TARGET_*_RUNNER` removed when `no_runner`.
fn wp256_real_cargo_ci(
    repo: &Path,
    cargo_home: &Path,
    target_dir: &Path,
    test_root: &Path,
    steps: &[&str],
    no_runner: bool,
) -> std::process::Output {
    let real_cargo = ci::cargo();
    let mut cmd = Command::new(&real_cargo);
    cmd.arg("xtask").arg("ci");
    for s in steps {
        cmd.args(["--step", s]);
    }
    cmd.current_dir(repo)
        .env("CARGO", &real_cargo)
        .env("CARGO_HOME", cargo_home)
        .env("CARGO_TARGET_DIR", target_dir)
        .env("SLIP_TEST_ROOT", test_root)
        .env_remove("SLIP_BLESS")
        .env_remove("SLIP_CI_HOST_ROOT")
        .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
        .env_remove("CARGO_BUILD_TARGET")
        .env_remove("CARGO_BUILD_TARGET_DIR")
        .env_remove("MAKEFLAGS");
    if no_runner {
        for (k, _) in std::env::vars_os() {
            if let Some(ks) = k.to_str()
                && ks.starts_with("CARGO_TARGET_")
                && ks.ends_with("_RUNNER")
            {
                cmd.env_remove(&k);
            }
        }
    }
    cmd.output().unwrap()
}

/// WP-256 N-a (`spec/harness.md` §2, `spec/landed/harness/WP-256.md`; the
/// probe's case W7): a target directory whose path holds `=` passes the
/// entry probe with real cargo, `ci: ok`. With `/usr/bin/env --` as the
/// probe's runner, `env` read `<target>/debug/xtask` as `NAME=VALUE` and the
/// gate failed with `ci: FAILED (cargo-env)`. Runs with the caller's runner
/// (`scripts/env.sh`'s, when set) and with none.
#[test]
fn wp256_na_target_dir_with_equals_passes_the_probe() {
    let f = Fixture::empty("wp256-na-equals");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("tgt=1");
    let cargo_home = outer.join("cargo_home");
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::write(cargo_home.join("config.toml"), "").unwrap();
    write_fr3_real_cargo_workspace(&repo);
    for no_runner in [false, true] {
        let out = wp256_real_cargo_ci(
            &repo,
            &cargo_home,
            &target_dir,
            &outer,
            &["clang-lint"],
            no_runner,
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(0),
            "no_runner={no_runner}: `=` in the target directory must pass:\n\
             stdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert!(stdout.contains("ci: ok\n"), "{stdout}");
        assert!(!stdout.contains("cargo-env"), "{stdout}");
    }
}

/// WP-256 N-a (`spec/landed/harness/WP-256.md`, "The entry probe's runner"
/// item 1): the probe's runner is `<xtask> ci-env-exec` when the gate's own
/// executable is known and its path is a single word for cargo; otherwise
/// the `env --` pass-through.
#[test]
fn wp256_na_probe_runner_choice() {
    let path = std::env::var_os("PATH");
    let r = ci::ci_env_passthrough_runner(Some(Path::new("/w/tgt=1/debug/xtask")), path.as_deref());
    assert_eq!(r, OsString::from("/w/tgt=1/debug/xtask ci-env-exec"));
    for xtask in [None, Some(Path::new("/w/a b/debug/xtask")), Some(Path::new(""))] {
        let r = ci::ci_env_passthrough_runner(xtask, path.as_deref());
        let r = r.to_string_lossy();
        assert!(r.ends_with("env --"), "{xtask:?}: {r}");
        assert!(!r.contains(ci::CI_ENV_EXEC), "{xtask:?}: {r}");
    }
}

/// WP-256 N-a (`spec/landed/harness/WP-256.md`, "The entry probe's runner"
/// item 2): `xtask ci-env-exec` starts its program with every argument
/// unchanged (`NAME=VALUE`-shaped, `--`, option-shaped, not UTF-8) and with
/// exactly its own environment; status 2 without a program, 127 when it
/// cannot start one.
#[test]
fn wp256_na_ci_env_exec_passes_arguments_and_environment_unchanged() {
    use std::os::unix::ffi::OsStrExt as _;
    let xtask = env!("CARGO_BIN_EXE_xtask");
    // The environment: exactly what was given, nothing added or removed.
    let out = Command::new(xtask)
        .args(["ci-env-exec", xtask, "ci-env"])
        .env_clear()
        .env("ZZ_A", "1")
        .env("ZZ_EQ", "has=eq")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let got = ci::parse_nul_env(&out.stdout).unwrap();
    let want: BTreeMap<OsString, OsString> = [
        (OsString::from("ZZ_A"), OsString::from("1")),
        (OsString::from("ZZ_EQ"), OsString::from("has=eq")),
    ]
    .into_iter()
    .collect();
    assert_eq!(got, want);

    // The arguments: unchanged, none read.
    let odd = OsString::from(std::ffi::OsStr::from_bytes(b"/w/\xff=1/debug/xtask"));
    let out = Command::new(xtask)
        .arg("ci-env-exec")
        .args(["/bin/sh", "-c", "printf '%s|' \"$@\"", "sh", "X=1", "--", "--help"])
        .arg("/w/tgt=1/debug/xtask")
        .arg(&odd)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let mut want = b"X=1|--|--help|/w/tgt=1/debug/xtask|".to_vec();
    want.extend_from_slice(odd.as_bytes());
    want.push(b'|');
    assert_eq!(out.stdout, want);

    let out = Command::new(xtask).arg("ci-env-exec").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = Command::new(xtask).args(["ci-env-exec", "/nonexistent/zz-prog"]).output().unwrap();
    assert_eq!(out.status.code(), Some(127));
}

/// WP-256 N-b (`spec/harness.md` §2 residue (3), the probe's case W3): the
/// entry probe sets `CARGO_TARGET_<TRIPLE>_RUNNER` itself for its one
/// command, so a plain (not forced) `[env]` entry of that name, with no
/// runner exported, is not seen: `ci: ok` on `clang-lint`, which reads no
/// runner. A residue pin; the forced entry is seen and fails the gate.
#[test]
fn wp256_nb_plain_env_runner_entry_is_not_seen() {
    let f = Fixture::empty("wp256-nb-env-runner");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&cargo_home).unwrap();
    write_fr3_real_cargo_workspace(&repo);
    let runner_var = test_runner::runner_env_var(&host_target_triple());

    std::fs::write(
        cargo_home.join("config.toml"),
        format!("[env]\n{runner_var} = \"/zz-not-a-runner\"\n"),
    )
    .unwrap();
    let out = wp256_real_cargo_ci(&repo, &cargo_home, &target_dir, &outer, &["clang-lint"], true);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "plain:\nstdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("ci: ok\n"), "{stdout}");

    std::fs::write(
        cargo_home.join("config.toml"),
        format!("[env]\n{runner_var} = {{ value = \"/zz-not-a-runner\", force = true }}\n"),
    )
    .unwrap();
    let out = wp256_real_cargo_ci(&repo, &cargo_home, &target_dir, &outer, &["clang-lint"], true);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "forced:\n{stdout}");
    assert!(stdout.contains(&format!("ci: cargo adds {runner_var} ")), "{stdout}");
    assert!(stdout.contains("ci: FAILED (cargo-env)\n"), "{stdout}");
    assert!(!stdout.contains("==> "), "{stdout}");
}

/// WP-256 N-c (`spec/harness.md` §2 residue (1), the probe's case W6, which is
/// 246c's case C): the `PATH` cargo's children see is recorded nowhere. With
/// `[env] PATH = { value = "<evil>:<PATH>", force = true }` and a logging
/// `cc` in `<evil>`, `cargo xtask ci --step test` is `ci: ok`, the gate's own
/// `cargo test --no-run` links `tiny`'s test with that `cc`, and the `host:`
/// line does not name `<evil>`. A residue pin.
#[test]
fn wp256_nc_path_cargo_children_see_is_not_recorded() {
    let f = Fixture::empty("wp256-nc-path");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    let target_dir = outer.join("target");
    let cargo_home = outer.join("cargo_home");
    let evil = outer.join("evil");
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&cargo_home).unwrap();
    std::fs::create_dir_all(&evil).unwrap();
    write_fr3_real_cargo_workspace(&repo);
    let sys_path = std::env::var_os("PATH").unwrap_or_default();
    let real_cc = std::env::split_paths(&sys_path)
        .map(|d| d.join("cc"))
        .find(|p| p.is_file())
        .expect("cc on PATH (rustc's linker)");
    let evil_log = outer.join("evil.log");
    let evil_cc = evil.join("cc");
    std::fs::write(
        &evil_cc,
        format!(
            "#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\necho \"cc $*\" >> '{}'\nexec '{}' \"$@\"\n",
            evil_log.display(),
            real_cc.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&evil_cc, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&evil_cc);
    let forced =
        std::env::join_paths(std::iter::once(evil.clone()).chain(std::env::split_paths(&sys_path)))
            .unwrap();
    std::fs::write(
        cargo_home.join("config.toml"),
        format!(
            "[env]\nPATH = {{ value = \"{}\", force = true }}\n",
            json_escape(&forced.to_string_lossy())
        ),
    )
    .unwrap();
    let out = wp256_real_cargo_ci(&repo, &cargo_home, &target_dir, &outer, &["test"], false);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("ci: ok\n"), "{stdout}");
    let logged = std::fs::read_to_string(&evil_log).unwrap_or_default();
    assert!(
        logged.lines().any(|l| l.contains("tiny")),
        "the gate's build of `tiny` must link with <evil>/cc:\n{logged}"
    );
    let host = stdout.lines().find(|l| l.starts_with("host: ")).expect("host: line");
    assert!(!host.contains(&*evil.to_string_lossy()), "the host: line names <evil>: {host}");
}

/// The WP-246 FR3 real-cargo workspace plus `p` (a build script setting
/// `PFEAT` from feature `extra`; a test that checks its runtime `OUT_DIR` and
/// `PFEAT` against its own compile-time ones) and `q` (depends on `p`, and on
/// `p` again as a build dependency, with `extra` when `extra_on_build_dep`).
fn write_wp256_build_dep_workspace(repo: &Path, default_members: &str, extra_on_build_dep: bool) {
    write_fr3_real_cargo_workspace(repo);
    let repo_write = |rel: &str, text: &str| {
        let p = repo.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
    };
    repo_write(
        "Cargo.toml",
        &format!(
            "[workspace]\nmembers = [\"xtask\", \"tiny\", \"p\", \"q\"]\n\
             default-members = [{default_members}]\nresolver = \"2\"\n"
        ),
    );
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
/// Cargo runs a package's build script twice:
/// - `R7`: `p` is both a default member and a build-dependency of `q` with
///   feature `extra` (resolver 2) -> `p`'s `own_run` test passes with its own
///   `OUT_DIR` and `PFEAT=false` (`ci: ok`);
/// - `S2-config`: `[build] target = "<triple>"` in `.cargo/config.toml` with
///   `CARGO_BUILD_TARGET` unset -> Cargo handles it natively (`ci: ok`);
/// - `S2-env`: `CARGO_BUILD_TARGET=<triple>` exported -> Cargo runs `p`'s
///   build script twice (host + target), giving `p`'s test its own
///   target-side `OUT_DIR` and env -> `ci: ok`;
/// - `untested-dep`: `p` not a default member -> `ci: ok`.
#[test]
fn wp258_two_build_script_runs_receive_cargos_exact_env() {
    let f = Fixture::empty("wp258-two-build-runs");
    let outer = f.root().canonicalize().unwrap();
    let target_dir = outer.join("target");
    std::fs::create_dir_all(&target_dir).unwrap();
    let triple = host_target_triple();
    for (case, default_members, extra, build_target_cfg, build_target_env) in [
        ("R7", "\"tiny\", \"p\", \"q\"", true, false, false),
        ("S2-config", "\"tiny\", \"p\", \"q\"", false, true, false),
        ("S2-env", "\"tiny\", \"p\", \"q\"", false, true, true),
        ("untested-dep", "\"tiny\", \"q\"", true, false, false),
    ] {
        let dir = outer.join(case);
        let repo = dir.join("repo");
        let cargo_home = dir.join("cargo_home");
        std::fs::create_dir_all(&cargo_home).unwrap();
        std::fs::write(cargo_home.join("config.toml"), "").unwrap();
        write_wp256_build_dep_workspace(&repo, default_members, extra);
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
        common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &dir);
        if build_target_env {
            common::set_fixture_env(&mut base, "CARGO_BUILD_TARGET", &triple);
        }
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
        cmd.args(["ci", "--step", "test"]).current_dir(&repo).env_clear().envs(base);
        let out = cmd.output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{case}:\nstdout:\n{stdout}\nstderr:\n{stderr}");
        assert!(stdout.contains("ci: ok\n"), "{case}: {stdout}");
    }
}

/// WP-258 (Design 258r contract item 6; flipped from
/// `wp258_test_runner_refuses_cargo_config_runners`): real cargo, every
/// `CARGO_TARGET_*_RUNNER` removed for R1–R4:
/// - R1: home `[target.<triple>] runner = A`, repo `cfg(all())` runner B;
/// - R2: home `cfg(target_pointer_width = "64")` runner W;
/// - R3: parent-directory `[target.<triple>] runner = "rel/runA"`;
/// - R4: home `cfg(debug_assertions)` runner D (and `cfg(target_feature = "neon")`).
///
/// Each case gives the exact verdict of the reference command
/// (`SLIP_REQUIRE_ALL=1 cargo test --no-fail-fast -- --show-output`), and the
/// printing runner proves Cargo's exact chosen runner ran under the gate too.
/// When `CARGO_TARGET_<T>_RUNNER` is exported alongside config-file runners,
/// it beats every config file and runs deferred.
#[test]
#[allow(clippy::too_many_lines, reason = "real-cargo R1–R4 and env-beats-config matrix")]
fn wp258_config_runners_are_cargos() {
    let f = Fixture::empty("wp258-config-runners");
    let outer = f.root().canonicalize().unwrap();
    let target_dir = outer.join("target");
    let empty_home = outer.join("empty_home");
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&empty_home).unwrap();
    let triple = host_target_triple();
    let runner_var = test_runner::runner_env_var(&triple);
    let real_cargo = ci::cargo();

    let runner = |path: &Path, tag: &str, log: &Path| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            format!(
                "#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\necho \"{tag} $*\" >> '{}'\nexec \"$@\"\n",
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        common::wait_executable(path);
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
        let repo = dir.join("repo");
        let cargo_home = dir.join("cargo_home");
        let log = dir.join("runner.log");
        std::fs::create_dir_all(&cargo_home).unwrap();
        write_fr3_real_cargo_workspace(&repo);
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
                let cfg = repo.join(".cargo/config.toml");
                let text = format!(
                    "{}\n[target.'cfg(all())']\nrunner = \"{}\"\n",
                    std::fs::read_to_string(&cfg).unwrap(),
                    b.display()
                );
                std::fs::write(&cfg, text).unwrap();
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
                runner(&dir.join("rel/runA"), "A-parent", &log);
                runner(&repo.join("rel/runA"), "A-repo", &log);
                std::fs::create_dir_all(dir.join(".cargo")).unwrap();
                std::fs::write(
                    dir.join(".cargo/config.toml"),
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
        common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &dir);

        // Reference command verdict + runner tag.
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

        // Gate verdict + runner tag must match reference command.
        let _ = std::fs::remove_file(&log);
        let mut gate_env = base.clone();
        common::set_fixture_env(&mut gate_env, "CARGO_MANIFEST_DIR", repo.join("xtask"));
        let gate_out = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(["ci", "--step", "test"])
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
        assert_eq!(gate_tags, ref_tags, "{case}: gate must run cargo's exact runner");
        if case != "R4-neon" {
            assert!(!gate_tags.is_empty(), "{case}: printing runner must have executed");
        }
    }

    // Env beats config: with R1 + R3 config runners present simultaneously,
    // exporting `CARGO_TARGET_<T>_RUNNER` gives `ci: ok`, runs deferred, names
    // the variable's runner in the header, and only the variable's runner wraps
    // test binaries.
    let dir = outer.join("env-beats-config");
    let repo = dir.join("repo");
    let cargo_home = dir.join("cargo_home");
    let log = dir.join("runner.log");
    std::fs::create_dir_all(&cargo_home).unwrap();
    write_fr3_real_cargo_workspace(&repo);
    let (a, b, env_r) = (dir.join("runA"), dir.join("runB"), dir.join("runEnv"));
    runner(&a, "A", &log);
    runner(&b, "B", &log);
    runner(&dir.join("rel/runA"), "REL", &log);
    runner(&env_r, "ENV", &log);
    std::fs::create_dir_all(dir.join(".cargo")).unwrap();
    std::fs::write(
        dir.join(".cargo/config.toml"),
        format!("[target.{triple}]\nrunner = \"rel/runA\"\n"),
    )
    .unwrap();
    std::fs::write(
        cargo_home.join("config.toml"),
        format!("[target.{triple}]\nrunner = \"{}\"\n", a.display()),
    )
    .unwrap();
    let repo_cfg = repo.join(".cargo/config.toml");
    let repo_text = format!(
        "{}\n[target.'cfg(all())']\nrunner = \"{}\"\n",
        std::fs::read_to_string(&repo_cfg).unwrap(),
        b.display()
    );
    std::fs::write(&repo_cfg, repo_text).unwrap();

    let mut base = common::gate_fixture_env();
    common::set_fixture_env(&mut base, "CARGO", &real_cargo);
    common::set_fixture_env(&mut base, "CARGO_HOME", &cargo_home);
    common::set_fixture_env(&mut base, "HOME", &empty_home);
    common::set_fixture_env(&mut base, "CARGO_TARGET_DIR", &target_dir);
    common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &dir);
    common::set_fixture_env(&mut base, "CARGO_MANIFEST_DIR", repo.join("xtask"));
    common::set_fixture_env(&mut base, &runner_var, &env_r);
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["ci", "--step", "test"])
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

/// WP-258 carried VPA (kills mutants M6a/M6b): `build_specs` sets every
/// `CARGO_PKG_*` from `cargo metadata` (including `CARGO_PKG_RUST_VERSION`,
/// `CARGO_PKG_README`, and `CARGO_PKG_LICENSE_FILE`), and `execute_one` strips
/// inherited `CARGO_PKG_*` and `CARGO_MANIFEST_*` (from `cargo run --package
/// xtask` or the caller) so `xtask`'s own metadata never leaks into tested
/// packages.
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
    // Give `xtask` its own rust-version, readme, and license-file so any leak
    // into `q` (which sets none of them) is caught immediately.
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
    // Exact VPA shape: package `p` has rust-version, readme, license-file.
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
    // Package `q` has NO rust-version, readme, or license-file: must see `""`
    // (matching `env!`), NEVER `xtask`'s `"1.86"` / `"XTASK_README.md"` / `"XTASK_LICENSE"`.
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
    common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &outer);
    let out = Command::new(&real_cargo)
        .args(["xtask", "ci", "--step", "test"])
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

/// WP-258 carried N2: the gate runs test binaries with Cargo's exact dynamic
/// library search path (`LD_LIBRARY_PATH` / `DYLD_FALLBACK_LIBRARY_PATH`) from
/// `build-script-executed` `linked_paths` plus the `ci-env` probe's library
/// path so BOTH shapes pass with real cargo (`ci: ok`):
/// - (a) `nativep`'s build script builds `libpl.so` into `OUT_DIR` (even under
///   a target dir containing `=`) and links it dynamically (`dylib=pl`);
/// - (b) proc-macro member `pm` with lib `#[test]`s linking `libstd-*.so`.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "real-cargo N2(a) native dylib and N2(b) proc-macro tests"
)]
fn wp258_n2_library_search_path_native_dylib_and_proc_macro() {
    let f = Fixture::empty("wp258-n2-dylib");
    let outer = f.root().canonicalize().unwrap();
    let repo = outer.join("repo");
    // Include `=` in the target dir to verify `linked_paths` kind-prefix
    // stripping never mangles `=` in directory names.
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
    repo_write(
        "xtask/Cargo.toml",
        "[package]\nname = \"xtask\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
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

    // N2(a): build script compiles `libpl.so` into `OUT_DIR` and links it.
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

    // N2(b): proc-macro crate with lib `#[test]`s (links `libstd-*.so`).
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
        let out = wp256_real_cargo_ci(&repo, &cargo_home, &target_dir, &outer, &["test"], true);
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

/// Writes a real-cargo test workspace with an `xtask` shim and the given
/// members plus `.cargo/config.toml` preamble.
fn wp258_real_workspace(repo: &Path, members: &[(&str, &[(&str, &str)])], config: &str) {
    let repo_write = |rel: &str, text: &str| {
        let p = repo.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&p, text).unwrap();
    };
    let names: Vec<String> = members.iter().map(|(n, _)| format!("\"{n}\"")).collect();
    repo_write(
        "Cargo.toml",
        &format!(
            "[workspace]\nmembers = [\"xtask\", {0}]\ndefault-members = [{0}]\nresolver = \"2\"\n",
            names.join(", ")
        ),
    );
    repo_write(
        ".cargo/config.toml",
        &format!("{config}[alias]\nxtask = \"run --quiet --package xtask --\"\n"),
    );
    repo_write(
        "xtask/Cargo.toml",
        "[package]\nname = \"xtask\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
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
    for (name, files) in members {
        for (rel, text) in *files {
            repo_write(&format!("{name}/{rel}"), text);
        }
    }
}

/// Runs plain `cargo test` (real cargo) in `repo` with every caller runner
/// variable removed.
fn wp258_plain_cargo_test(
    repo: &Path,
    cargo_home: &Path,
    target_dir: &Path,
) -> std::process::Output {
    let mut cmd = Command::new(ci::cargo());
    cmd.arg("test")
        .current_dir(repo)
        .env("CARGO_HOME", cargo_home)
        .env("CARGO_TARGET_DIR", target_dir)
        .env_remove("CARGO_BUILD_TARGET")
        .env_remove("CARGO_BUILD_TARGET_DIR")
        .env_remove("MAKEFLAGS")
        .env_remove("LD_LIBRARY_PATH");
    for (k, _) in std::env::vars_os() {
        if let Some(ks) = k.to_str()
            && ((ks.starts_with("CARGO_TARGET_") && ks.ends_with("_RUNNER"))
                || ks.starts_with("CARGO_BIN_EXE_"))
        {
            cmd.env_remove(&k);
        }
    }
    cmd.output().unwrap()
}

/// WP-258 Ruling A (Finding 2, N2 library search path): when a build script
/// emits `rustc-link-search` for a directory outside Cargo's target directory,
/// Cargo omits that directory from the test binary's dynamic library search
/// path (`filter_dynamic_search_path`) so `cargo test` fails (exit 127). Because
/// the gate captures Cargo's exact runtime environment directly, the gate fails
/// identically instead of giving a wrong `ci: ok`.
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
    let ct = wp258_plain_cargo_test(&repo, &cargo_home, &target_dir);
    assert!(!ct.status.success(), "cargo test must fail (library outside target dir)");

    let out = wp256_real_cargo_ci(&repo, &cargo_home, &target_dir, &outer, &["test"], true);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(!stdout.contains("ci: ok"), "cargo test fails; the gate must not pass:\n{stdout}");
    assert!(stdout.contains("ci: FAILED (test)"), "{stdout}");
}

/// WP-258 Ruling A (Finding 3, full env diff against Cargo + VPA precedence):
/// a package with `links = "zzl"`, auto-detected `README.md`, `rust-version`,
/// and a build script emitting both `FROM_BUILD=1` and
/// `CARGO_PKG_NAME=overridden`. Asserts that EVERY `CARGO*`, `*LIBRARY_PATH*`,
/// `OUT_DIR`, `FROM_BUILD*`, and `_CWD` seen by both the unit test (`p`) and
/// the integration test (`it`) under the gate matches plain `cargo test`
/// 1-for-1 (including Cargo's precedence where `CARGO_PKG_NAME` stays `"p"`
/// rather than `"overridden"`, and `CARGO_MANIFEST_LINKS=zzl`).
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
    common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &outer);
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
        .args(["ci", "--step", "test"])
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

/// Runs the Design 258r reference command (`SLIP_REQUIRE_ALL=1 cargo test
/// --no-fail-fast [pkg_args…] -- --show-output`) and the gate (`xtask ci
/// --step <step>`) in the exact same base environment built from
/// `common::gate_fixture_env()`.
#[allow(clippy::too_many_arguments, reason = "explicit differential harness inputs")]
fn wp258_run_ref_and_gate(
    repo: &Path,
    cargo_home: &Path,
    empty_home: &Path,
    target_dir: &Path,
    scratch: &Path,
    xtask_bin: &Path,
    step_name: &str,
    pkg_args: &[&str],
    extra_env: &[(&str, OsString)],
    prepend_path: Option<&Path>,
) -> (std::process::Output, std::process::Output) {
    let real_cargo = ci::cargo();
    let mut base = common::gate_fixture_env();
    common::set_fixture_env(&mut base, "CARGO", &real_cargo);
    common::set_fixture_env(&mut base, "CARGO_HOME", cargo_home);
    common::set_fixture_env(&mut base, "HOME", empty_home);
    common::set_fixture_env(&mut base, "CARGO_TARGET_DIR", target_dir);
    common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", scratch);
    common::remove_fixture_env(&mut base, "CARGO_BUILD_TARGET");
    if let Some(dir) = prepend_path {
        let cur_path =
            base.iter().find(|(k, _)| k == "PATH").map(|(_, v)| v.clone()).unwrap_or_default();
        let joined = std::env::join_paths(
            std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&cur_path)),
        )
        .unwrap();
        common::set_fixture_env(&mut base, "PATH", joined);
    }
    for (k, v) in extra_env {
        common::set_fixture_env(&mut base, k, v);
    }

    let mut ref_env = base.clone();
    common::set_fixture_env(&mut ref_env, ci::REQUIRE_ALL, "1");
    let mut ref_args: Vec<&str> = vec!["test", "--no-fail-fast"];
    ref_args.extend_from_slice(pkg_args);
    ref_args.extend_from_slice(&["--", "--show-output"]);
    let ref_out = Command::new(&real_cargo)
        .args(&ref_args)
        .current_dir(repo)
        .env_clear()
        .envs(ref_env)
        .output()
        .unwrap();

    let mut gate_env = base;
    common::set_fixture_env(&mut gate_env, "CARGO_MANIFEST_DIR", repo.join("xtask"));
    let gate_out = Command::new(xtask_bin)
        .args(["ci", "--step", step_name])
        .current_dir(repo)
        .env_clear()
        .envs(gate_env)
        .output()
        .unwrap();

    (ref_out, gate_out)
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
    std::fs::write(
        &marker,
        format!(
            "#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n\
             printf 'ARG1=%s\\n' \"$1\" >> '{}'\n\
             shift\nexec \"$@\"\n",
            marker_log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&marker, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&marker);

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
/// "replay drops the last record / ignores a failing record's status"):
/// with 3 test binaries (lib + 2 integration tests), every postponed record is
/// replayed and a failure in the last binary fails the step.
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

    let write_ws = |z_fails: bool| {
        let z_assert = if z_fails { "assert!(false, \"last binary failed\");" } else { "" };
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
                            "#[test]\nfn t_z() {{ std::fs::write(\"{}/z\", \"1\").unwrap(); {z_assert} }}\n",
                            markers.display()
                        ),
                    ),
                ],
            )],
            "",
        );
    };

    // 1. All 3 pass -> all 3 markers created, deferred, `ci: ok`.
    write_ws(false);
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
    write_ws(true);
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
/// `<arg 1>` exec'ed anyway"): a relative runner `./rel.sh` in
/// `CARGO_TARGET_<T>_RUNNER` makes `ci-run-test` write `fallback` and exit 3,
/// and the gate falls back cleanly to plain `cargo test`, printing the serial
/// note and matching Cargo's verdict (both passing and failing).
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
    let write_rel = |body: &str| {
        std::fs::write(&rel, format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}")).unwrap();
        std::fs::set_permissions(&rel, std::fs::Permissions::from_mode(0o755)).unwrap();
        common::wait_executable(&rel);
    };
    let runner_var = test_runner::runner_env_var(&host_target_triple());

    // 1. Passing relative runner: wrapper requests fallback -> plain cargo test succeeds.
    write_rel(&format!("echo \"REL:$1\" >> '{}'\nexec \"$@\"\n", rel_log.display()));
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
    write_rel("exit 7\n");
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

/// Normalises only the random per-run `rustdoctestXXXXXX` temp directory name
/// generated by rustdoc so doc-test `argv[0]` values compare deterministically.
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
                 out.push_str(&format!(\"ARGV={{:?}}\\n\", &args[1..]));\n\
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

    // Copy xtask to a directory with a space in its path to force plain mode.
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

        // Reference run.
        let mut base = common::gate_fixture_env();
        common::set_fixture_env(&mut base, "CARGO", ci::cargo());
        common::set_fixture_env(&mut base, "CARGO_HOME", &cargo_home);
        common::set_fixture_env(&mut base, "HOME", &empty_home);
        common::set_fixture_env(&mut base, "CARGO_TARGET_DIR", &target_dir);
        common::set_fixture_env(&mut base, "SLIP_TEST_ROOT", &outer);
        common::remove_fixture_env(&mut base, "CARGO_BUILD_TARGET");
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

        // Gate run.
        let mut gate_env = base;
        common::set_fixture_env(&mut gate_env, "CARGO_MANIFEST_DIR", repo.join("xtask"));
        let gate_out = Command::new(xtask_bin)
            .args(["ci", "--step", "test"])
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

        // Zero-exceptions exact equality on every dump (argv, cwd, full env).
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

/// WP-258 (Design 258r §9 C1): real-cargo differential matrix across all 8
/// workspace shapes and all runner/config/target configurations. Asserts
/// `gate says ci: ok` ⟺ `cargo test exit status 0` with no per-case expected
/// verdict hardcoded, while asserting separately that both passing and failing
/// outcomes occurred, every D case ran deferred, and every P case ran plain.
#[test]
#[allow(clippy::too_many_lines, reason = "complete Design 258r §9 differential matrix")]
fn wp258_differential_gate_equals_cargo_test() {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Mode {
        Any,
        D,
        P,
    }

    let f = Fixture::empty("wp258-diff");
    let outer = f.root().canonicalize().unwrap();
    let empty_home = outer.join("empty_home");
    std::fs::create_dir_all(&empty_home).unwrap();
    let xtask_real = PathBuf::from(env!("CARGO_BIN_EXE_xtask"));
    let space_dir = outer.join("dir with space");
    std::fs::create_dir_all(&space_dir).unwrap();
    let xtask_space = space_dir.join("xtask");
    std::fs::copy(&xtask_real, &xtask_space).unwrap();
    std::fs::set_permissions(&xtask_space, std::fs::Permissions::from_mode(0o755)).unwrap();

    let triple = host_target_triple();
    let runner_var = test_runner::runner_env_var(&triple);
    let other_runner_var = if triple.starts_with("x86_64") {
        "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER"
    } else {
        "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER"
    };

    let make_script = |path: &Path, body: &str| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}")).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        common::wait_executable(path);
    };

    let mut saw_pass = 0usize;
    let mut saw_fail = 0usize;
    let mut saw_deferred = 0usize;
    let mut saw_plain = 0usize;

    let mut check_case = |label: &str,
                          repo: &Path,
                          cargo_home: &Path,
                          target_dir: &Path,
                          xtask_bin: &Path,
                          step: &str,
                          pkg_args: &[&str],
                          extra_env: &[(&str, OsString)],
                          prepend_path: Option<&Path>,
                          mode: Mode| {
        let (ref_out, gate_out) = wp258_run_ref_and_gate(
            repo,
            cargo_home,
            &empty_home,
            target_dir,
            &outer,
            xtask_bin,
            step,
            pkg_args,
            extra_env,
            prepend_path,
        );
        let ref_ok = ref_out.status.success();
        let gate_stdout = String::from_utf8_lossy(&gate_out.stdout);
        let gate_stderr = String::from_utf8_lossy(&gate_out.stderr);
        let gate_ok = gate_out.status.success() && gate_stdout.contains("ci: ok\n");
        assert_eq!(
            gate_ok,
            ref_ok,
            "DIFFERENTIAL MISMATCH on `{label}`: ref_ok={ref_ok}, gate_ok={gate_ok}\n\
             --- ref stderr ---\n{}\n--- gate stdout ---\n{gate_stdout}\n--- gate stderr ---\n{gate_stderr}",
            String::from_utf8_lossy(&ref_out.stderr)
        );
        if ref_ok {
            saw_pass += 1;
        } else {
            saw_fail += 1;
        }
        let is_plain = gate_stdout.contains("note: running through cargo, serially");
        let is_deferred = gate_stdout.contains(&format!("{step}: running "));
        if is_plain {
            saw_plain += 1;
        }
        if is_deferred {
            saw_deferred += 1;
        }
        match mode {
            Mode::D => {
                assert!(
                    !is_plain && is_deferred,
                    "`{label}` marked D must run deferred:\n{gate_stdout}"
                );
            }
            Mode::P => {
                assert!(is_plain, "`{label}` marked P must run plain:\n{gate_stdout}");
                if gate_ok {
                    assert!(
                        gate_stdout.contains("; cargo test)"),
                        "`{label}` plain ok line missing `; cargo test)`:\n{gate_stdout}"
                    );
                }
            }
            Mode::Any => {}
        }
    };

    // --- Shared workspace cases (Workspaces 1–8) ---
    let ws_target = outer.join("ws-target");
    let clean_home = outer.join("clean_home");
    std::fs::create_dir_all(&clean_home).unwrap();

    // Workspace 1: lib, bin, integration tests (passing; failing unit; failing integration).
    for (tag, unit_ok, it_ok) in
        [("ws1-pass", true, true), ("ws1-fail-unit", false, true), ("ws1-fail-it", true, false)]
    {
        let repo = outer.join(tag);
        wp258_real_workspace(
            &repo,
            &[(
                "w1",
                &[
                    (
                        "Cargo.toml",
                        "[package]\nname = \"w1\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                    ),
                    (
                        "src/lib.rs",
                        &format!(
                            "pub fn one() -> i32 {{ 1 }}\n#[test]\nfn u() {{ assert!({unit_ok}); }}\n"
                        ),
                    ),
                    (
                        "src/main.rs",
                        "fn main() {}\n#[test]\nfn b() { assert_eq!(w1::one(), 1); }\n",
                    ),
                    ("tests/it.rs", &format!("#[test]\nfn it() {{ assert!({it_ok}); }}\n")),
                ],
            )],
            "",
        );
        check_case(
            tag,
            &repo,
            &clean_home,
            &ws_target,
            &xtask_real,
            "test",
            &[],
            &[],
            None,
            Mode::D,
        );
    }

    // Workspace 2: link-failing example; example with `test = true` and failing test;
    // bench that does not compile (cargo test passes!).
    {
        let repo = outer.join("ws2-link-fail-example");
        wp258_real_workspace(
            &repo,
            &[(
                "w2a",
                &[
                    (
                        "Cargo.toml",
                        "[package]\nname = \"w2a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                    ),
                    ("src/lib.rs", "#[test]\nfn ok() {}\n"),
                    (
                        "examples/ex.rs",
                        "unsafe extern \"C\" { fn missing_sym_w2a(); }\nfn main() { unsafe { missing_sym_w2a() }; }\n",
                    ),
                ],
            )],
            "",
        );
        check_case(
            "ws2-link-fail-example",
            &repo,
            &clean_home,
            &ws_target,
            &xtask_real,
            "test",
            &[],
            &[],
            None,
            Mode::Any,
        );

        let repo = outer.join("ws2-example-test-true");
        wp258_real_workspace(
            &repo,
            &[(
                "w2b",
                &[
                    (
                        "Cargo.toml",
                        "[package]\nname = \"w2b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                         [[example]]\nname = \"extest\"\ntest = true\n",
                    ),
                    ("src/lib.rs", "#[test]\nfn ok() {}\n"),
                    ("examples/extest.rs", "fn main() {}\n#[test]\nfn bad() { assert!(false); }\n"),
                ],
            )],
            "",
        );
        check_case(
            "ws2-example-test-true",
            &repo,
            &clean_home,
            &ws_target,
            &xtask_real,
            "test",
            &[],
            &[],
            None,
            Mode::D,
        );

        let repo = outer.join("ws2-broken-bench");
        wp258_real_workspace(
            &repo,
            &[(
                "w2c",
                &[
                    (
                        "Cargo.toml",
                        "[package]\nname = \"w2c\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                         [[bench]]\nname = \"broken\"\nharness = false\n",
                    ),
                    ("src/lib.rs", "#[test]\nfn ok() {}\n"),
                    ("benches/broken.rs", "this does not compile at all !!!\n"),
                ],
            )],
            "",
        );
        check_case(
            "ws2-broken-bench",
            &repo,
            &clean_home,
            &ws_target,
            &xtask_real,
            "test",
            &[],
            &[],
            None,
            Mode::D,
        );
    }

    // Workspace 3: `harness = false`: exits 0; exits 1; treats unknown args as filters.
    for (tag, body) in [
        ("ws3-harness-ok", "fn main() {}"),
        ("ws3-harness-fail", "fn main() { std::process::exit(1); }"),
        (
            "ws3-harness-strict-args",
            "fn main() { if std::env::args().skip(1).any(|a| a == \"--show-output\") { std::process::exit(2); } }",
        ),
    ] {
        let repo = outer.join(tag);
        wp258_real_workspace(
            &repo,
            &[(
                "w3",
                &[
                    (
                        "Cargo.toml",
                        "[package]\nname = \"w3\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                         [[test]]\nname = \"h\"\nharness = false\n",
                    ),
                    ("tests/h.rs", body),
                ],
            )],
            "",
        );
        check_case(
            tag,
            &repo,
            &clean_home,
            &ws_target,
            &xtask_real,
            "test",
            &[],
            &[],
            None,
            Mode::D,
        );
    }

    // Workspace 4: build script with rustc-env (incl. CARGO_PKG_NAME), links,
    // link-search inside OUT_DIR vs outside target dir, plus resolver-2 double run.
    {
        let out_lib = outer.join("ws4-outside-lib");
        std::fs::create_dir_all(&out_lib).unwrap();
        std::fs::write(out_lib.join("o.c"), "int o_val(void) { return 7; }\n").unwrap();
        assert!(
            Command::new("cc")
                .args(["-shared", "-fPIC", "-o"])
                .arg(out_lib.join("libo.so"))
                .arg(out_lib.join("o.c"))
                .status()
                .unwrap()
                .success()
        );
        let repo_in = outer.join("ws4-build-in");
        wp258_real_workspace(
            &repo_in,
            &[
                (
                    "w4p",
                    &[
                        (
                            "Cargo.toml",
                            "[package]\nname = \"w4p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                             links = \"w4l\"\n[features]\nextra = []\n",
                        ),
                        (
                            "build.rs",
                            "use std::process::Command;\n\
                             fn main() {\n\
                                 let out = std::env::var(\"OUT_DIR\").unwrap();\n\
                                 let c = format!(\"{out}/i.c\");\n\
                                 std::fs::write(&c, \"int i_val(void) { return 9; }\\n\").unwrap();\n\
                                 let so = format!(\"{out}/libi.so\");\n\
                                 assert!(Command::new(\"cc\").args([\"-shared\", \"-fPIC\", \"-o\", &so, &c]).status().unwrap().success());\n\
                                 println!(\"cargo:rustc-link-search=native={out}\");\n\
                                 println!(\"cargo:rustc-link-lib=dylib=i\");\n\
                                 println!(\"cargo:rustc-env=CARGO_PKG_NAME=over\");\n\
                                 println!(\"cargo:rustc-env=W4FEAT={}\", std::env::var(\"CARGO_FEATURE_EXTRA\").is_ok());\n\
                             }\n",
                        ),
                        (
                            "src/lib.rs",
                            "unsafe extern \"C\" { fn i_val() -> i32; }\n\
                             pub fn f() -> &'static str { env!(\"W4FEAT\") }\n\
                             #[test]\nfn ok() {\n\
                                 assert_eq!(unsafe { i_val() }, 9);\n\
                                 assert_eq!(std::env::var(\"CARGO_PKG_NAME\").unwrap(), \"w4p\");\n\
                                 assert_eq!(std::env::var(\"OUT_DIR\").unwrap(), env!(\"OUT_DIR\"));\n\
                                 assert_eq!(std::env::var(\"W4FEAT\").unwrap(), env!(\"W4FEAT\"));\n\
                             }\n",
                        ),
                    ],
                ),
                (
                    "w4q",
                    &[
                        (
                            "Cargo.toml",
                            "[package]\nname = \"w4q\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                             [dependencies]\nw4p = { path = \"../w4p\" }\n\
                             [build-dependencies]\nw4p = { path = \"../w4p\", features = [\"extra\"] }\n",
                        ),
                        ("build.rs", "fn main() { let _ = w4p::f(); }\n"),
                        ("src/lib.rs", "#[test]\nfn q_ok() { assert_eq!(w4p::f(), \"false\"); }\n"),
                    ],
                ),
            ],
            "",
        );
        check_case(
            "ws4-build-in-and-double-run",
            &repo_in,
            &clean_home,
            &ws_target,
            &xtask_real,
            "test",
            &[],
            &[],
            None,
            Mode::D,
        );

        let repo_out = outer.join("ws4-build-outside");
        let build_out = format!(
            "fn main() {{\n\
                 println!(\"cargo:rustc-link-search=native={}\");\n\
                 println!(\"cargo:rustc-link-lib=dylib=o\");\n\
             }}\n",
            out_lib.display()
        );
        wp258_real_workspace(
            &repo_out,
            &[(
                "w4out",
                &[
                    (
                        "Cargo.toml",
                        "[package]\nname = \"w4out\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                    ),
                    ("build.rs", &build_out),
                    (
                        "src/lib.rs",
                        "unsafe extern \"C\" { fn o_val() -> i32; }\n\
                         #[test]\nfn links() { assert_eq!(unsafe { o_val() }, 7); }\n",
                    ),
                ],
            )],
            "",
        );
        check_case(
            "ws4-build-outside",
            &repo_out,
            &clean_home,
            &ws_target,
            &xtask_real,
            "test",
            &[],
            &[],
            None,
            Mode::D,
        );
    }

    // Workspace 5: doc tests (failing; should_panic + compile_fail + edition 2024;
    // bin-only; doctest = false).
    {
        let repo_dfail = outer.join("ws5-doc-fail");
        wp258_real_workspace(
            &repo_dfail,
            &[(
                "w5a",
                &[
                    (
                        "Cargo.toml",
                        "[package]\nname = \"w5a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                    ),
                    (
                        "src/lib.rs",
                        "/// ```\n/// assert!(false);\n/// ```\npub fn f() {}\n#[test]\nfn u() {}\n",
                    ),
                ],
            )],
            "",
        );
        check_case(
            "ws5-doc-fail",
            &repo_dfail,
            &clean_home,
            &ws_target,
            &xtask_real,
            "test",
            &[],
            &[],
            None,
            Mode::D,
        );

        let repo_dok = outer.join("ws5-doc-kinds");
        wp258_real_workspace(
            &repo_dok,
            &[(
                "w5b",
                &[
                    (
                        "Cargo.toml",
                        "[package]\nname = \"w5b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                    ),
                    (
                        "src/lib.rs",
                        "/// ```should_panic\n/// panic!(\"expected\");\n/// ```\n\
                         /// ```compile_fail\n/// let x: i32 = \"not an int\";\n/// ```\n\
                         pub fn g() {}\n#[test]\nfn u() {}\n",
                    ),
                ],
            )],
            "",
        );
        check_case(
            "ws5-doc-should-panic-compile-fail",
            &repo_dok,
            &clean_home,
            &ws_target,
            &xtask_real,
            "test",
            &[],
            &[],
            None,
            Mode::D,
        );

        let repo_bin = outer.join("ws5-bin-only");
        wp258_real_workspace(
            &repo_bin,
            &[(
                "w5c",
                &[
                    (
                        "Cargo.toml",
                        "[package]\nname = \"w5c\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                    ),
                    ("src/main.rs", "fn main() {}\n#[test]\nfn b() {}\n"),
                ],
            )],
            "",
        );
        check_case(
            "ws5-bin-only",
            &repo_bin,
            &clean_home,
            &ws_target,
            &xtask_real,
            "test",
            &[],
            &[],
            None,
            Mode::D,
        );

        let repo_nodoc = outer.join("ws5-doctest-false");
        wp258_real_workspace(
            &repo_nodoc,
            &[(
                "w5d",
                &[
                    (
                        "Cargo.toml",
                        "[package]\nname = \"w5d\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                         [lib]\ndoctest = false\n",
                    ),
                    (
                        "src/lib.rs",
                        "/// ```\n/// assert!(false);\n/// ```\npub fn h() {}\n#[test]\nfn u() {}\n",
                    ),
                ],
            )],
            "",
        );
        check_case(
            "ws5-doctest-false",
            &repo_nodoc,
            &clean_home,
            &ws_target,
            &xtask_real,
            "test",
            &[],
            &[],
            None,
            Mode::D,
        );
    }

    // Workspace 6: required-features test that would fail; test = false target;
    // proc-macro crate with tests.
    {
        let repo_w6 = outer.join("ws6-features-procmacro");
        wp258_real_workspace(
            &repo_w6,
            &[
                (
                    "w6a",
                    &[
                        (
                            "Cargo.toml",
                            "[package]\nname = \"w6a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                             [features]\nnever_on = []\n\
                             [[test]]\nname = \"req\"\nrequired-features = [\"never_on\"]\n\
                             [[test]]\nname = \"disabled\"\ntest = false\n",
                        ),
                        ("src/lib.rs", "#[test]\nfn ok() {}\n"),
                        ("tests/req.rs", "#[test]\nfn boom() { assert!(false); }\n"),
                        ("tests/disabled.rs", "fn main() { panic!(\"must not run\"); }\n"),
                    ],
                ),
                (
                    "w6pm",
                    &[
                        (
                            "Cargo.toml",
                            "[package]\nname = \"w6pm\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
                             [lib]\nproc-macro = true\n",
                        ),
                        ("src/lib.rs", "extern crate proc_macro;\n#[test]\nfn pm_ok() {}\n"),
                    ],
                ),
            ],
            "",
        );
        check_case(
            "ws6-features-test-false-procmacro",
            &repo_w6,
            &clean_home,
            &ws_target,
            &xtask_real,
            "test",
            &[],
            &[],
            None,
            Mode::D,
        );
    }

    // Workspace 7: two packages with a test of the same name; default-members
    // selecting one while the other fails; and `-p` (`kiln` step shape).
    {
        let repo_w7 = outer.join("ws7-same-name-and-p");
        let write_w7 = |rel: &str, text: &str| {
            let p = repo_w7.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap();
        };
        write_w7(
            "Cargo.toml",
            "[workspace]\nmembers = [\"xtask\", \"p1\", \"p2\", \"failing_other\", \
             \"slip_kiln\", \"slip_digest\", \"slip_script\", \"slip_refactor\", \"slip_cli\"]\n\
             default-members = [\"p1\", \"p2\"]\nresolver = \"2\"\n",
        );
        write_w7(".cargo/config.toml", "[alias]\nxtask = \"run --quiet --package xtask --\"\n");
        write_w7(
            "xtask/Cargo.toml",
            "[package]\nname = \"xtask\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        let real_xtask_esc = env!("CARGO_BIN_EXE_xtask").replace('\\', "\\\\").replace('"', "\\\"");
        write_w7(
            "xtask/src/main.rs",
            &format!(
                "fn main() {{\n\
                     let st = std::process::Command::new(\"{real_xtask_esc}\")\n\
                         .args(std::env::args_os().skip(1)).status().unwrap();\n\
                     std::process::exit(st.code().unwrap_or(1));\n\
                 }}\n"
            ),
        );
        for pkg in ["p1", "p2"] {
            write_w7(
                &format!("{pkg}/Cargo.toml"),
                &format!("[package]\nname = \"{pkg}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
            );
            write_w7(&format!("{pkg}/src/lib.rs"), "");
            write_w7(&format!("{pkg}/tests/shared.rs"), "#[test]\nfn same_name() {}\n");
        }
        write_w7(
            "failing_other/Cargo.toml",
            "[package]\nname = \"failing_other\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        write_w7("failing_other/src/lib.rs", "#[test]\nfn fail_unselected() { assert!(false); }\n");
        for &kc in KILN_CRATES {
            write_w7(
                &format!("{kc}/Cargo.toml"),
                &format!("[package]\nname = \"{kc}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
            );
            write_w7(&format!("{kc}/src/lib.rs"), "#[test]\nfn k_ok() {}\n");
        }
        check_case(
            "ws7-default-members-same-name",
            &repo_w7,
            &clean_home,
            &ws_target,
            &xtask_real,
            "test",
            &[],
            &[],
            None,
            Mode::D,
        );
        let kiln_pkg_args: Vec<&str> = KILN_CRATES.iter().flat_map(|c| ["-p", c]).collect();
        check_case(
            "ws7-kiln-p-selects-passing",
            &repo_w7,
            &clean_home,
            &ws_target,
            &xtask_real,
            "kiln",
            &kiln_pkg_args,
            &[],
            None,
            Mode::D,
        );
    }

    // Workspace 8: cwd == manifest dir, env! == runtime, SLIP_CI_TEST_PLAN absent,
    // runner var restored to original value, and a test that invokes `cargo` itself.
    {
        let repo_w8 = outer.join("ws8-self-check");
        let w8_runner = outer.join("w8-runner.sh");
        make_script(&w8_runner, "exec \"$@\"\n");
        let w8_runner_val = format!("{} --orig", w8_runner.display());
        let w8_runner_esc = json_escape(&w8_runner_val);
        let lib_rs = format!(
            "#[test]\nfn check_env_cwd_and_cargo() {{\n\
                 assert_eq!(std::env::current_dir().unwrap(), std::path::Path::new(env!(\"CARGO_MANIFEST_DIR\")));\n\
                 assert_eq!(std::env::var(\"CARGO_PKG_NAME\").unwrap(), env!(\"CARGO_PKG_NAME\"));\n\
                 assert_eq!(std::env::var(\"CARGO_PKG_VERSION\").unwrap(), env!(\"CARGO_PKG_VERSION\"));\n\
                 assert!(std::env::var_os(\"SLIP_CI_TEST_PLAN\").is_none());\n\
                 assert_eq!(std::env::var(\"{runner_var}\").unwrap(), \"{w8_runner_esc}\");\n\
                 let st = std::process::Command::new(std::env::var_os(\"CARGO\").unwrap())\n\
                     .arg(\"--version\").status().unwrap();\n\
                 assert!(st.success());\n\
             }}\n"
        );
        wp258_real_workspace(
            &repo_w8,
            &[(
                "w8",
                &[
                    (
                        "Cargo.toml",
                        "[package]\nname = \"w8\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                    ),
                    ("src/lib.rs", &lib_rs),
                ],
            )],
            "",
        );
        check_case(
            "ws8-cwd-env-restore-nested-cargo",
            &repo_w8,
            &clean_home,
            &ws_target,
            &xtask_real,
            "test",
            &[],
            &[(&runner_var, OsString::from(&w8_runner_val))],
            None,
            Mode::D,
        );
    }

    // --- Configurations matrix on a shared base workspace ---
    let cfg_target = outer.join("cfg-target");
    let cfg_outer = outer.join("cfg-cases");
    let cfg_repo = cfg_outer.join("repo");
    wp258_real_workspace(
        &cfg_repo,
        &[(
            "tiny",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                ("src/lib.rs", "#[test]\nfn ok() { assert_eq!(1 + 1, 2); }\n"),
            ],
        )],
        "",
    );
    let r_pass = outer.join("runners/pass.sh");
    let r_args = outer.join("runners/args.sh");
    let r_bare_dir = outer.join("runners/bare_bin");
    let r_bare = r_bare_dir.join("wp258-bare-runner");
    let r_rel = cfg_repo.join("rel.sh");
    let r_exit3 = outer.join("runners/exit3.sh");
    let r_noop = outer.join("runners/noop.sh");
    let r_parent_rel = cfg_outer.join("parent_rel.sh");
    make_script(&r_pass, "exec \"$@\"\n");
    make_script(&r_args, "[ \"$1\" = --flag ] || exit 9; shift; exec \"$@\"\n");
    make_script(&r_bare, "exec \"$@\"\n");
    make_script(&r_rel, "exec \"$@\"\n");
    make_script(&r_exit3, "exit 3\n");
    make_script(&r_noop, "exit 0\n");
    make_script(&r_parent_rel, "exec \"$@\"\n");

    let cfg_home = outer.join("cfg_home");
    std::fs::create_dir_all(&cfg_home).unwrap();
    let alias_hdr = "[alias]\nxtask = \"run --quiet --package xtask --\"\n";
    let reset_configs = || {
        let _ = std::fs::remove_file(cfg_outer.join(".cargo/config.toml"));
        let _ = std::fs::remove_file(cfg_repo.join(".cargo/extra.toml"));
        let _ = std::fs::remove_file(cfg_home.join("config.toml"));
        std::fs::write(cfg_repo.join(".cargo/config.toml"), alias_hdr).unwrap();
    };

    // Env-based configurations.
    reset_configs();
    check_case(
        "cfg-no-runner",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[],
        None,
        Mode::D,
    );
    check_case(
        "cfg-var-abs",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, r_pass.as_os_str().to_os_string())],
        None,
        Mode::D,
    );
    check_case(
        "cfg-var-with-args",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, OsString::from(format!("{} --flag", r_args.display())))],
        None,
        Mode::D,
    );
    check_case(
        "cfg-var-nbsp",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, OsString::from(format!("{}\u{00a0}--flag", r_args.display())))],
        None,
        Mode::D,
    );
    check_case(
        "cfg-var-bare-on-path",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, OsString::from("wp258-bare-runner"))],
        Some(&r_bare_dir),
        Mode::D,
    );
    check_case(
        "cfg-var-rel-fallback",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, OsString::from("./rel.sh"))],
        None,
        Mode::P,
    );
    check_case(
        "cfg-var-empty",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, OsString::from(""))],
        None,
        Mode::Any,
    );
    check_case(
        "cfg-var-whitespace-only",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, OsString::from("   "))],
        None,
        Mode::Any,
    );
    check_case(
        "cfg-var-other-triple",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[(other_runner_var, r_exit3.as_os_str().to_os_string())],
        None,
        Mode::D,
    );
    check_case(
        "cfg-var-exit3",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, r_exit3.as_os_str().to_os_string())],
        None,
        Mode::D,
    );
    check_case(
        "cfg-var-noop-exit0",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, r_noop.as_os_str().to_os_string())],
        None,
        Mode::D,
    );
    check_case(
        "cfg-build-target-env",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[("CARGO_BUILD_TARGET", OsString::from(&triple))],
        None,
        Mode::D,
    );
    check_case(
        "cfg-xtask-space-path",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_space,
        "test",
        &[],
        &[],
        None,
        Mode::P,
    );

    // File-based configurations.
    reset_configs();
    std::fs::write(
        cfg_repo.join(".cargo/config.toml"),
        format!("{alias_hdr}[target.{triple}]\nrunner = \"{}\"\n", r_pass.display()),
    )
    .unwrap();
    check_case(
        "cfg-file-triple",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[],
        None,
        Mode::Any,
    );

    reset_configs();
    std::fs::write(
        cfg_repo.join(".cargo/config.toml"),
        format!("{alias_hdr}[target.'cfg(all())']\nrunner = \"{}\"\n", r_pass.display()),
    )
    .unwrap();
    check_case(
        "cfg-file-cfg-all",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[],
        None,
        Mode::P,
    );

    // Both a file `cfg` runner and the env variable -> D (env beats file cfg!).
    check_case(
        "cfg-file-cfg-and-var",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[(&runner_var, r_pass.as_os_str().to_os_string())],
        None,
        Mode::D,
    );

    // Runner reached through `include`.
    reset_configs();
    std::fs::write(
        cfg_repo.join(".cargo/config.toml"),
        format!("include = [\"extra.toml\"]\n{alias_hdr}"),
    )
    .unwrap();
    std::fs::write(
        cfg_repo.join(".cargo/extra.toml"),
        format!("[target.{triple}]\nrunner = \"{}\"\n", r_pass.display()),
    )
    .unwrap();
    check_case(
        "cfg-file-include",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[],
        None,
        Mode::Any,
    );

    // Relative runner in a parent directory's config.
    reset_configs();
    std::fs::create_dir_all(cfg_outer.join(".cargo")).unwrap();
    std::fs::write(
        cfg_outer.join(".cargo/config.toml"),
        format!("[target.{triple}]\nrunner = \"parent_rel.sh\"\n"),
    )
    .unwrap();
    check_case(
        "cfg-file-parent-rel",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[],
        None,
        Mode::Any,
    );

    // Runner in `$CARGO_HOME/config.toml` + array runner.
    reset_configs();
    std::fs::write(
        cfg_home.join("config.toml"),
        format!("[target.{triple}]\nrunner = [\"{}\", \"--flag\"]\n", r_args.display()),
    )
    .unwrap();
    check_case(
        "cfg-home-array-runner",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[],
        None,
        Mode::Any,
    );

    // File triple runner that exits 3 (runs in place in B -> B_ok == false -> fails!).
    reset_configs();
    std::fs::write(
        cfg_home.join("config.toml"),
        format!("[target.{triple}]\nrunner = \"{}\"\n", r_exit3.display()),
    )
    .unwrap();
    check_case(
        "cfg-file-triple-exit3",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[],
        None,
        Mode::Any,
    );

    // `[build] target` in a file + UTF-8 BOM + `\x41` escape.
    reset_configs();
    std::fs::write(
        cfg_repo.join(".cargo/config.toml"),
        format!("\u{feff}{alias_hdr}[build]\ntarget = \"{triple}\"\n[xtask_note]\nv = \"\\x41\"\n"),
    )
    .unwrap();
    check_case(
        "cfg-file-build-target-bom-hex",
        &cfg_repo,
        &cfg_home,
        &cfg_target,
        &xtask_real,
        "test",
        &[],
        &[],
        None,
        Mode::D,
    );

    assert!(
        saw_pass > 0 && saw_fail > 0,
        "corpus must hold both outcomes: pass={saw_pass} fail={saw_fail}"
    );
    assert!(
        saw_deferred > 0 && saw_plain > 0,
        "corpus must exercise both modes: deferred={saw_deferred} plain={saw_plain}"
    );
}

/// WP-258 (Design 258r §9 C1 removal pins): source greps over `xtask/src`
/// proving the test step holds no model of Cargo (no scanner, no runner parser,
/// no whitespace splitter, no target selection flags, no `rustc -vV` reachable
/// from `run_test_step`, no `join(` in `ci-run-test`).
#[test]
fn wp258_test_step_holds_no_model_of_cargo() {
    let root = xtask::repo_root();
    let src_dir = root.join("xtask/src");
    let read_src = |rel: &str| std::fs::read_to_string(src_dir.join(rel)).unwrap();

    let ci_rs = read_src("ci.rs");
    let tr_rs = read_src("test_runner.rs");
    let exec_rs = read_src("ci_env_exec.rs");

    // 1. Deleted Cargo-model identifiers absent from all of `xtask/src/*.rs`.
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
    ];
    for entry in std::fs::read_dir(&src_dir).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&p).unwrap();
            for pat in banned_anywhere {
                assert!(
                    !text.contains(pat),
                    "{} must not contain deleted Cargo-model symbol `{pat}`",
                    p.display()
                );
            }
        }
    }

    // 2. Zero `split_ascii_whitespace` or `split_whitespace` in ci.rs / test_runner.rs / ci_env_exec.rs.
    for (name, text) in
        [("ci.rs", &ci_rs), ("test_runner.rs", &tr_rs), ("ci_env_exec.rs", &exec_rs)]
    {
        for pat in ["split_ascii_whitespace", "split_whitespace"] {
            assert!(!text.contains(pat), "{name} must not contain `{pat}`");
        }
    }

    // 3. Test step (`run_test_step` + its helpers in `ci.rs`) contains no Cargo selection flags
    //    and never calls `target_triple_with_env` / `rustc` / `-vV`.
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

    // 5. `ci-run-test` (`run_test_main` in `ci_env_exec.rs`) contains no `join(`.
    let run_test_start = exec_rs.find("pub fn run_test_main(").unwrap();
    assert!(
        !exec_rs[run_test_start..].contains("join("),
        "ci-run-test must not call `join(` on arguments"
    );
}

/// WP-258 (Design 258r §6 C4 tripwire): tests that start the gate or real cargo
/// build their environment from `common::gate_fixture_env()` rather than
/// hand-building toolchain environments with manual `CARGO_HOME` / `RUSTUP_*`
/// copies.
#[test]
fn wp258_fixtures_use_the_toolchain_base() {
    let root = xtask::repo_root();
    let common_mod = std::fs::read_to_string(root.join("xtask/tests/common/mod.rs")).unwrap();
    assert!(
        common_mod.contains("pub fn gate_fixture_env()"),
        "common/mod.rs must define gate_fixture_env"
    );
    for key in ["PATH", "HOME", "CARGO", "CARGO_HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN"] {
        assert!(common_mod.contains(&format!("\"{key}\"")), "gate_fixture_env must copy `{key}`");
    }

    // No test file outside `common/mod.rs` may hand-build a toolchain env vec
    // with `OsString::from("CARGO_HOME")` / `OsString::from("RUSTUP_HOME")`
    // (except the frozen `wp240_cargo_command_strips_pair_test_vars_from_all_steps`
    // fixture and the pure unit test of `find_cargo_env_injections`).
    for rel in ["xtask/tests/ci.rs", "xtask/tests/test_runner.rs", "xtask/tests/transform.rs"] {
        let text = std::fs::read_to_string(root.join(rel)).unwrap();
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
