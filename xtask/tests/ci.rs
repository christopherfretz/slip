//! `cargo xtask ci` (spec/harness.md §2), with a fake `cargo`: a shell
//! script that logs its arguments, fails when they contain the word in
//! `FAKE_CARGO_FAIL`, and serves fixture JSON streams for `metadata`,
//! `clippy`, and `test --no-run`. The test build stream points at stub
//! executables. Dedicated fixtures exercise real Cargo builds.

#![cfg(unix)]

#[path = "common/ci_support.rs"]
mod ci_support;
mod common;

use ci_support::{
    FakeHost, fake_search_json, host_clang_oracle_line, host_slip_toolchain_json,
    host_target_triple, json_escape, replace_fixture_script, repo_root, write_cargo_script,
    write_cargo_script_with_config, write_fake_cargo, write_proxy_slip_cli, write_script,
};
use common::Fixture;
use std::collections::BTreeMap;
use std::ffi::OsString;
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
    if [ \"$1\" = clippy ]; then\n\
      case \" $* \" in\n\
        *\" -p slip_kiln \"*) dump_file \"$FAKE_CARGO_KILN_CLIPPY_JSON\" ;;\n\
        *) dump_file \"$FAKE_CARGO_CLIPPY_JSON\" ;;\n\
      esac\n\
      exit 0\n\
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

// Clippy checks test targets but does not link their executables.
fn clippy_stream(package: &str, debug_assertions: bool) -> String {
    format!(
        r#"{{"reason":"compiler-artifact","package_id":"path+file:///fake/crates/{package}#0.0.0","manifest_path":"/fake/crates/{package}/Cargo.toml","target":{{"kind":["lib"],"name":"{package}","src_path":"/fake/crates/{package}/src/lib.rs"}},"profile":{{"test":true,"debug_assertions":{debug_assertions},"overflow_checks":true,"opt_level":"0"}},"executable":null}}
{{"reason":"build-finished","success":true}}
"#
    )
}

struct FakeEnv {
    f: Fixture,
    cargo: PathBuf,
    log: PathBuf,
    xtask_log: PathBuf,
    meta: PathBuf,
    test_json: PathBuf,
    kiln_json: PathBuf,
    toolchain_json: PathBuf,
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
        let cargo = f.path("bin/cargo");
        common::write_executable(&cargo, FAKE).unwrap();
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
                r#"{{"reason":"compiler-artifact","package_id":"{def_id}","manifest_path":"{}","target":{{"kind":["test"],"name":"{tname}","src_path":"{}"}},"profile":{{"test":true,"debug_assertions":true,"overflow_checks":true,"opt_level":"0"}},"executable":"{}"}}"#,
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
                r#"{{"reason":"compiler-artifact","package_id":"{kiln_id}","manifest_path":"{}","target":{{"kind":["test"],"name":"kiln_check","src_path":"{}"}},"profile":{{"test":true,"debug_assertions":true,"overflow_checks":true,"opt_level":"0"}},"executable":"{}"}}"#,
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
        f.write("clippy.jsonl", &clippy_stream("fake_default", true));
        f.write("kiln-clippy.jsonl", &clippy_stream("slip_kiln", true));
        let toolchain_json = target_dir.join("toolchain.json");
        // Replace the repo's local resource_dir path with a portable path so
        // `FakeEnv` tests running `lint` (`local-paths`) on a non-git dir pass.
        let portable_tc = host_slip_toolchain_json().replace(
            &repo_root().join("kiln/resource").to_string_lossy().into_owned(),
            "/opt/fake-kiln/resource",
        );
        std::fs::write(&toolchain_json, portable_tc).unwrap();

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
            toolchain_json,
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
        // test-scratch: one case owner: the environment map supplies this fixture's private root.
        common::set_fixture_env(&mut vars, "SLIP_TEST_ROOT", self.f.root().as_os_str());
        common::set_fixture_env(&mut vars, "CARGO_TARGET_DIR", self.target_dir.as_os_str());
        common::set_fixture_env(&mut vars, "CARGO_HOME", self.cargo_home.as_os_str());
        let mut env = ci::StepEnv::from_vars(vars, None, 4);
        env.probe_runner = Some(PathBuf::from(env!("CARGO_BIN_EXE_xtask")));
        env
    }

    fn xtask_cmd(&self, a: &[&str], fail: &str) -> Command {
        self.xtask_cmd_with_cargo(a, &self.wrapped(fail))
    }

    fn xtask_cmd_with_cargo(&self, a: &[&str], cargo: &Path) -> Command {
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
            .env("CARGO", cargo)
            .env("CARGO_HOME", &self.cargo_home)
            .env("CARGO_TARGET_DIR", &self.target_dir)
            .env("SLIP_TEST_ROOT", self.f.root())
            .env_remove("CARGO_BUILD_TARGET")
            .env_remove("MAKEFLAGS");
        cmd
    }

    fn wrapped(&self, fail: &str) -> PathBuf {
        self.wrapped_with_config(fail, "")
    }

    fn wrapped_with_config(&self, fail: &str, config: &str) -> PathBuf {
        write_fake_cargo(
            &self.f,
            "bin/wrap",
            &format!(
                "real_xtask={}\n\
                 capture_test_runner=1\n\
                 slip_toolchain_json={}\n\
                 exec={}\n\
                 env.FAKE_CARGO_LOG={}\n\
                 env.FAKE_CARGO_FAIL={fail}\n\
                 env.FAKE_CARGO_META={}\n\
                 env.FAKE_CARGO_TEST_JSON={}\n\
                 env.FAKE_CARGO_KILN_JSON={}\n\
                 env.FAKE_CARGO_CLIPPY_JSON={}\n\
                 env.FAKE_CARGO_KILN_CLIPPY_JSON={}\n{config}",
                env!("CARGO_BIN_EXE_xtask"),
                self.toolchain_json.display(),
                self.cargo.display(),
                self.log.display(),
                self.meta.display(),
                self.test_json.display(),
                self.kiln_json.display(),
                self.f.path("clippy.jsonl").display(),
                self.f.path("kiln-clippy.jsonl").display(),
            ),
        )
    }

    fn clippy_dispatch(&self) -> String {
        format!(
            "if [ \"$1\" = clippy ]; then\n\
               case \" $* \" in *\" -p slip_kiln \"*) cat '{kiln}' ;; *) cat '{default}' ;; esac\n\
               exit 0\n\
             fi",
            kiln = self.f.path("kiln-clippy.jsonl").display(),
            default = self.f.path("clippy.jsonl").display(),
        )
    }

    fn fake_xtask(&self, fail: &str) -> PathBuf {
        let clang_line = host_clang_oracle_line().replace('\'', "'\\''");
        replace_fixture_script(
            &self.f,
            "bin/fake-xtask",
            &format!(
                "if [ \"$1\" = ci-run-test ]; then exec '{}' \"$@\"; fi\n\
                 echo \"$*\" >> '{}'\n\
                 case \" $* \" in *\" {fail} \"*) exit 1 ;; esac\n\
                 printf '%s\\n' '{clang_line}'\n\
                 exit 0\n",
                env!("CARGO_BIN_EXE_xtask"),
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
    // The `test` step identifies its clang oracle (WP-283): `slip toolchain
    // --json` is queried before any step, its build reading the metadata.
    assert_eq!(
        normalise_cargo_log(&log),
        "metadata --no-deps --format-version 1\n\
         fmt --all --check\n\
         clippy --all-targets --message-format=json-render-diagnostics -- -D warnings\n\
         metadata --no-deps --format-version 1\n\
         test --no-run --message-format=json-render-diagnostics\n\
         metadata --no-deps --format-version 1\n\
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
        "metadata --no-deps --format-version 1\n\
         test --no-run --message-format=json-render-diagnostics\n\
         metadata --no-deps --format-version 1\n\
         test --no-fail-fast --config <SENTINEL> -- --show-output\n\
         test --no-fail-fast -- --show-output\n"
    );
    // B failed before cargo ran a binary: no record, so the attempt is
    // void and the plain run (which fails too) is the verdict.
    assert!(
        out.contains(&format!("(no record of 1 of 1 test binaries{})", ci::NO_RECORD_CAUSES)),
        "{out}"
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
    assert_eq!(
        log,
        "metadata --no-deps --format-version 1\nfmt --all --check\nclippy --all-targets --message-format=json-render-diagnostics -- -D warnings\n"
    );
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

// Read the stand-in's original argv, before it consumes Cargo's flags.
fn assert_pinned_cargo_invocations(log: &Path) -> Vec<Vec<String>> {
    use slip_model::json;
    let expected = [
        "profile.dev.debug-assertions=true",
        "profile.dev.overflow-checks=true",
        "profile.dev.opt-level=0",
        "profile.dev.panic=\"unwind\"",
        "profile.test.debug-assertions=true",
        "profile.test.overflow-checks=true",
        "profile.test.opt-level=0",
        "profile.test.panic=\"unwind\"",
    ];
    let mut compiling = Vec::new();
    for line in std::fs::read_to_string(log).unwrap().lines() {
        let row = json::parse(line.as_bytes()).unwrap();
        let args: Vec<_> =
            row.as_array().unwrap().iter().map(|arg| arg.as_str().unwrap()).collect();
        let mut iter = args.iter().copied();
        let Some(sub) = iter.next() else { continue };
        if !matches!(sub, "build" | "check" | "clippy" | "run" | "test") {
            assert!(!args.contains(&"--config"), "{args:?}");
            continue;
        }
        let mut bare = vec![sub];
        let mut pins = Vec::new();
        while let Some(arg) = iter.next() {
            match arg {
                "--" => {
                    bare.push(arg);
                    bare.extend(iter);
                    break;
                }
                // The test step's runner sentinel (note 258r2 §4) is B's own
                // `--config`, not a profile pin.
                "--config" => match iter.next().expect("value after --config") {
                    v if v.starts_with("target.'cfg(not(slip_ci_") => {
                        bare.extend(["--config", "<SENTINEL>"]);
                    }
                    v => pins.push(v),
                },
                _ => bare.push(arg),
            }
        }
        assert_eq!(pins, expected, "{args:?}");
        compiling.push(bare.into_iter().map(str::to_owned).collect());
    }
    compiling
}

// §2: the full gate, over a fixture so the `lint` step is deterministic:
// the order of all nine steps, cargo's commands, and direct xtask spawn.
#[test]
fn s2_full_gate_order() {
    let env = FakeEnv::new("full", &[("alpha", "echo alpha-ok")]);
    let cargo_argv = env.f.path("cargo-argv.jsonl");
    let wrap = env.wrapped_with_config("", &format!("log_argv={}\n", cargo_argv.display()));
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
            "metadata --no-deps --format-version 1\n\
             fmt --all --check\n\
             clippy --all-targets --message-format=json-render-diagnostics -- -D warnings\n\
             metadata --no-deps --format-version 1\n\
             test --no-run --message-format=json-render-diagnostics\n\
             metadata --no-deps --format-version 1\n\
             test --no-fail-fast --config <SENTINEL> -- --show-output\n\
             clippy {k} --all-targets --message-format=json-render-diagnostics -- -D warnings\n\
             metadata --no-deps --format-version 1\n\
             test --no-run --message-format=json-render-diagnostics {k}\n\
             metadata --no-deps --format-version 1\n\
             test --no-fail-fast {k} --config <SENTINEL> -- --show-output\n\
             check --workspace --release --all-targets\n"
        )
    );
    assert_eq!(std::fs::read_to_string(&env.xtask_log).unwrap(), "transform --clang-lint\n");
    let calls = assert_pinned_cargo_invocations(&cargo_argv);
    let bare: Vec<_> = calls.iter().map(|args| args.join(" ")).collect();
    assert_eq!(bare.len(), 9, "{bare:?}");
    assert!(bare.iter().any(|args| args == "run --quiet --package xtask -- ci-env"), "{bare:?}");
    assert!(
        bare.iter()
            .any(|args| args == "build -p slip_cli --message-format=json-render-diagnostics"),
        "{bare:?}"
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
    for run_count in 1..=2 {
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
        assert_eq!(
            std::fs::read_to_string(&env.log).unwrap(),
            "metadata --no-deps --format-version 1\n".repeat(run_count),
        );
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
    assert_eq!(
        std::fs::read_to_string(&env.xtask_log).unwrap(),
        format!("transform --slip {}\n", wrap.display()),
    );
    assert_eq!(
        std::fs::read_to_string(&env.log).unwrap(),
        "metadata --no-deps --format-version 1\n",
        "Cargo only supplies the workspace metadata for the Slip build",
    );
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
    assert_eq!(
        std::fs::read_to_string(&env.log).unwrap(),
        "metadata --no-deps --format-version 1\n",
        "Cargo only supplies the workspace metadata for the Slip build",
    );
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
    let _ = replace_fixture_script(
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
    let _ = replace_fixture_script(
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

/// `spec/exec.md` §3: `SLIP_JOBSERVER_STRICT` is part of the gate's
/// environment, and a `MAKEFLAGS` that is not UTF-8 is passed on unchanged and
/// still announces its jobserver to the gate.
#[test]
fn wp637_gate_environment_keeps_the_jobserver_settings() {
    use std::os::unix::ffi::OsStringExt as _;
    let makeflags = OsString::from_vec(b" -j4 --jobserver-auth=fifo:/none/\xff".to_vec());
    let vars = [
        (OsString::from("MAKEFLAGS"), makeflags),
        (OsString::from("SLIP_JOBSERVER_STRICT"), OsString::from("1")),
    ];
    let env = ci::StepEnv::from_vars(vars.clone(), None, 4);
    for var in vars {
        assert!(env.gate_env.contains(&var), "{var:?}");
    }
    assert_eq!(env.dropped_slip_kiln_vars, [""; 0]);
    let (pool, _) = test_runner::resolve_pool(env.makeflags.as_deref(), 4);
    assert_eq!(pool.describe().as_deref(), Some("unusable, one job at a time"));
}

/// `spec/exec.md` §3: what the test binaries see of the caller's
/// `SLIP_JOBSERVER_STRICT`, and what the gate says of a jobserver it cannot
/// use because its path is not UTF-8.
#[test]
fn wp637_gate_run_keeps_the_jobserver_settings() {
    use std::os::unix::ffi::OsStringExt as _;
    let env = FakeEnv::new("wp637-jobserver", &[("alpha", "echo ok")]);
    let _ = replace_fixture_script(
        &env.f,
        "bins/alpha",
        &format!(
            ": > '{}/alpha'\n[ \"${{SLIP_JOBSERVER_STRICT-unset}}\" = \"$(cat '{}')\" ] || exit 49\n",
            env.markers.display(),
            env.f.path("want").display()
        ),
    );
    let gate = |strict: Option<&str>, makeflags: Option<OsString>| {
        env.f.write("want", strict.unwrap_or("unset"));
        let mut gate = env.xtask_cmd(&["--step", "test"], "");
        gate.envs(strict.map(|v| ("SLIP_JOBSERVER_STRICT", v)));
        gate.envs(makeflags.map(|v| ("MAKEFLAGS", v)));
        let out = gate.output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        assert_eq!(out.status.code(), Some(0), "{strict:?}: {stdout}");
        std::fs::remove_file(env.markers.join("alpha")).expect("alpha did not run");
        (stdout, String::from_utf8_lossy(&out.stderr).into_owned())
    };
    gate(Some("1"), None);
    let makeflags = OsString::from_vec(b" -j4 --jobserver-auth=fifo:/none/\xff".to_vec());
    let (stdout, stderr) = gate(None, Some(makeflags));
    assert!(stdout.contains("unusable, one job at a time"), "{stdout}");
    let said = "slip: warning: cannot use the jobserver `--jobserver-auth=fifo:/none/\u{fffd}` ";
    assert_eq!(stderr.matches(said).count(), 1, "{stderr}");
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
        expected_tests: None,
        member: 0,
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

/// WP-240 / WP-257: complete fake host passes `preflight` and prints every
/// required toolchain version, Kiln's resolved toolchain fields, and the Kiln
/// pin on the first `host:` line.
#[test]
fn wp240_host_line_and_complete_preflight_pass() {
    let host = FakeHost::complete("wp240-complete");
    let step_env = host.step_env();
    let opts = Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    assert!(ci::run(
        &opts,
        host.f.root(),
        host.fake_cargo.as_os_str(),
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
         kiln=7445c40de; \
         kiln.clang_compat=22; \
         kiln.llvm_dir={}; \
         kiln.llvm_major=19; \
         kiln.libcxx={}; \
         kiln.gcc={}; \
         kiln.resource_dir={}; \
         kiln.clangxx={}",
        bin_canon.join("clang++-19").display(),
        bin_canon.join("clang-19").display(),
        host.llvm_dir.display(),
        host.libcxx_dir.display(),
        host.gcc_dir.display(),
        host.resource_dir.display(),
        host.clangxx_path.display(),
    );
    assert_eq!(first, expected, "unexpected host line:\n{text}");
    assert!(text.contains("==> preflight\n"), "{text}");
    assert!(text.contains("preflight: ok ("), "{text}");
    assert!(text.contains("skips: none\nci: ok\n"), "{text}");
}

/// WP-240 / WP-257: removing EACH gate prerequisite one by one makes
/// `preflight` fail with an actionable message naming that prerequisite and
/// the apt package(s) to install, stopping the gate before `lint`.
#[test]
fn wp240_preflight_fails_for_each_missing_prerequisite() {
    enum DropItem {
        File(&'static str),
        NoLibcxx,
        NoGcc,
    }
    let cases: &[(&str, DropItem, &[&str])] = &[
        (
            "no-clang",
            DropItem::File("fake_bin/clang++-19"),
            &["`clang++-19`", "clang-19", "lld-19", "scripts/provision.sh --full"],
        ),
        (
            "no-clang-c",
            DropItem::File("fake_bin/clang-19"),
            &["`clang-19`", "clang-19", "lld-19", "scripts/provision.sh --full"],
        ),
        (
            "no-libcxx",
            DropItem::NoLibcxx,
            &["libc++", "libc++-19-dev", "libc++abi-19-dev", "scripts/provision.sh --full"],
        ),
        (
            "no-libstdcxx",
            DropItem::NoGcc,
            &["libstdc++", "build-essential", "scripts/provision.sh --full"],
        ),
        (
            "no-patch",
            DropItem::File("fake_bin/patch"),
            &["`patch`", "patch", "scripts/provision.sh --full"],
        ),
        ("no-df", DropItem::File("fake_bin/df"), &["`df`", "coreutils"]),
        ("no-git", DropItem::File("fake_bin/git"), &["`git`", "git"]),
        ("no-python3", DropItem::File("fake_bin/python3"), &["`python3`", "python3"]),
        (
            "no-cmake",
            DropItem::File("fake_bin/cmake"),
            &["`cmake`", "cmake", "scripts/provision.sh --full"],
        ),
        (
            "no-make",
            DropItem::File("fake_bin/make"),
            &["`make`", "make", "build-essential", "scripts/provision.sh --full"],
        ),
    ];

    for (tag, drop_item, needles) in cases {
        let host = FakeHost::complete(&format!("wp240-{tag}"));
        match drop_item {
            DropItem::File(rel) => std::fs::remove_file(host.f.path(rel)).unwrap(),
            DropItem::NoLibcxx => {
                host.write_toolchain_json(&format!(
                    r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
                    json_escape(&host.llvm_dir.to_string_lossy()),
                    json_escape(&host.clangxx_path.to_string_lossy()),
                    json_escape(&host.gcc_dir.to_string_lossy()),
                    json_escape(&host.libstdcxx_dir.to_string_lossy()),
                    json_escape(&host.resource_dir.to_string_lossy()),
                    host.default_search_json(),
                ));
            }
            DropItem::NoGcc => {
                host.write_toolchain_json(&format!(
                    r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"{}","search":{}}}"#,
                    json_escape(&host.llvm_dir.to_string_lossy()),
                    json_escape(&host.clangxx_path.to_string_lossy()),
                    json_escape(&host.libcxx_dir.to_string_lossy()),
                    json_escape(&host.libcxx_dir.to_string_lossy()),
                    json_escape(&host.resource_dir.to_string_lossy()),
                    host.default_search_json(),
                ));
            }
        }
        let step_env = host.step_env();
        let opts =
            Options { steps: vec!["preflight", "lint"], keep_going: false, ..Options::default() };
        let mut out = Vec::new();
        let ok = ci::run(
            &opts,
            host.f.root(),
            host.fake_cargo.as_os_str(),
            Path::new("/nonexistent/xtask"),
            &step_env,
            &mut out,
        );
        let text = String::from_utf8(out).unwrap();
        assert!(!ok, "{tag}: preflight must fail:\n{text}");
        assert!(text.contains("preflight: FAILED\n"), "{tag}:\n{text}");
        assert!(text.contains("ci: FAILED (preflight)\n"), "{tag}:\n{text}");
        assert!(!text.contains("==> lint"), "{tag}: must stop before lint:\n{text}");
        for needle in *needles {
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
    let _ = replace_fixture_script(
        &host1.f,
        "fake_bin/clang-19",
        "echo 'Debian clang version 19.1.7 (c-only)'\nexit 0\n",
    );
    let env1 = host1.step_env();
    let info1 = ci::probe_host_with_cargo(host1.f.root(), host1.fake_cargo.as_os_str(), &env1);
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

    // p2: `clang++-19` and `clang-19` only in fake_llvm_19/bin (NOT on PATH)
    // -> MUST fail preflight for both.
    let host2 = FakeHost::complete("wp240-sf1-p2");
    std::fs::remove_file(host2.f.path("fake_bin/clang++-19")).unwrap();
    std::fs::remove_file(host2.f.path("fake_bin/clang-19")).unwrap();
    let _ = write_script(
        &host2.f,
        "fake_llvm_19/bin/clang++-19",
        "echo 'Debian clang version 19.1.7 (llvm-bin)'\nexit 0\n",
    );
    let _ = write_script(
        &host2.f,
        "fake_llvm_19/bin/clang-19",
        "echo 'Debian clang version 19.1.7 (llvm-bin)'\nexit 0\n",
    );
    let env2 = host2.step_env();
    let info2 = ci::probe_host_with_cargo(host2.f.root(), host2.fake_cargo.as_os_str(), &env2);
    assert_eq!(info2.clang_pp_19, None, "/usr/lib/llvm-19/bin fallback must not pass preflight");
    assert_eq!(info2.clang_19, None, "/usr/lib/llvm-19/bin fallback must not pass preflight");
    let failures2 = ci::check_preflight(&info2, &env2);
    assert!(
        failures2.iter().any(|m| m.contains("`clang++-19`"))
            && failures2.iter().any(|m| m.contains("`clang-19`")),
        "clang++-19 and clang-19 off PATH must both fail preflight: {failures2:?}"
    );
}

/// WP-240 / WP-257 variants: failing clang stubs rejected, worktree `kiln/.git`
/// `gitdir:` + `packed-refs` + `SLIP_KILN_PIN` override, and all missing
/// prerequisites reported together.
#[test]
fn wp240_preflight_and_host_line_variants() {
    // 1a. Broken clang++-19 (non-zero probe) fails preflight.
    let host3 = FakeHost::complete("wp240-bad-clang");
    let _ = replace_fixture_script(&host3.f, "fake_bin/clang++-19", "exit 1\n");
    let step_env3 = host3.step_env();
    let info3 = ci::probe_host_with_cargo(host3.f.root(), host3.fake_cargo.as_os_str(), &step_env3);
    assert_eq!(info3.clang_pp_19, None);
    assert!(info3.clang_19.is_some());
    assert!(
        ci::check_preflight(&info3, &step_env3).iter().any(|m| m.contains("`clang++-19`")),
        "failing clang++-19 stub must fail preflight"
    );

    // 1b. Broken clang-19 (non-zero `--version`) also fails preflight (N-B).
    let host3b = FakeHost::complete("wp240-bad-clang-c");
    let _ = replace_fixture_script(&host3b.f, "fake_bin/clang-19", "exit 1\n");
    let step_env3b = host3b.step_env();
    let info3b =
        ci::probe_host_with_cargo(host3b.f.root(), host3b.fake_cargo.as_os_str(), &step_env3b);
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

    // 2. Worktree-style `kiln/.git` file pointing at a gitdir with `packed-refs`,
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

    // 3. Multiple missing prerequisites are ALL reported in one preflight pass.
    let host6 = FakeHost::complete("wp240-multi-missing");
    let empty_bin = host6.f.path("empty_bin");
    std::fs::create_dir_all(&empty_bin).unwrap();
    host6.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":null,"llvm_major":null,"clangxx":null,"libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":{}}}"#,
        host6.default_search_json(),
    ));
    let step_env6 = ci::StepEnv::isolated(Some(empty_bin.into_os_string()));
    let info6 = ci::probe_host_with_cargo(host6.f.root(), host6.fake_cargo.as_os_str(), &step_env6);
    let failures = ci::check_preflight(&info6, &step_env6);
    assert_eq!(failures.len(), 11, "all 11 prerequisites missing: {failures:#?}");
    let line = ci::format_host_line(&info6);
    assert!(
        line.contains("rustc=missing")
            && line.contains("; clang++-19=missing; clang++-19.path=missing;")
            && line.contains("; clang-19=missing; clang-19.path=missing;")
            && line.contains(
                "; kiln.llvm_dir=none; kiln.llvm_major=none; kiln.libcxx=none; kiln.gcc=none; \
                 kiln.resource_dir=/res; kiln.clangxx=none"
            ),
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
    let mut step_env = env.step_env();
    // Strip clang/patch/df from PATH while keeping rustc absent too — `--quick`
    // must still skip preflight completely.
    step_env.gate_env = vec![(OsString::from("PATH"), env.f.path("empty_bin").into_os_string())];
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

/// WP-240 / WP-257 CLI binary test: `--step preflight` in the compiled `xtask`
/// binary queries Kiln's toolchain via `CARGO` and passes when Kiln's libc++
/// matches `clang++-19`, and fails when libc++ is missing.
#[test]
fn wp240_cli_preflight_queries_kiln_toolchain() {
    let host = FakeHost::complete("wp240-cli-preflight");
    let env = FakeEnv::new("wp240-cli-preflight-ci", &[("alpha", "echo ok")]);

    let ok_out = env
        .xtask_cmd(&["--step", "preflight"], "")
        .env("CARGO", &host.fake_cargo)
        .env("PATH", &host.bin_dir)
        .output()
        .unwrap();
    let ok_stdout = String::from_utf8(ok_out.stdout).unwrap();
    assert_eq!(ok_out.status.code(), Some(0), "{ok_stdout}");
    assert!(ok_stdout.starts_with("host: "), "{ok_stdout}");
    assert!(ok_stdout.contains("preflight: ok ("), "{ok_stdout}");

    std::fs::remove_file(host.libcxx_dir.join("ranges")).unwrap();
    let bad_out = env
        .xtask_cmd(&["--step", "preflight"], "")
        .env("CARGO", &host.fake_cargo)
        .env("PATH", &host.bin_dir)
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
    let _ = replace_fixture_script(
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

/// Optional-compiler skip lines (`<test>: skipped: missing compiler <name>`)
/// are counted in `skips:` and allowed locally when `SLIP_CI_REQUIRE_NO_SKIPS`
/// is unset, while the hosted gate's switch fails on missing `g++-13`,
/// `g++-14`, or `clang++-19` and still permits optional compilers like
/// `clang++-22`.
#[test]
fn missing_compiler_skips_are_counted_locally_and_fail_in_hosted_gate() {
    let hosted_rule = "no volume that folds here; missing compiler g++-13; missing compiler g++-14; missing compiler clang++-19";
    let body = "echo 'tag_heads: skipped: missing compiler g++-13' >&2\n\
                echo 'header_check: skipped: missing compiler clang++-22' >&2\n";
    let env = FakeEnv::new("missing-compiler-skips", &[("alpha", body)]);

    // Local run (no SLIP_CI_REQUIRE_NO_SKIPS): passes and counts both skips.
    let local = env
        .xtask_cmd(&["--step", "test"], "")
        .env_remove(ci::REQUIRE_NO_SKIPS_ENV)
        .output()
        .unwrap();
    let local_out = String::from_utf8(local.stdout).unwrap();
    assert_eq!(local.status.code(), Some(0), "{local_out}");
    assert!(local_out.contains("skips: 2 total\n"), "{local_out}");
    assert!(local_out.contains("1x missing compiler g++-13\n"), "{local_out}");
    assert!(local_out.contains("1x missing compiler clang++-22\n"), "{local_out}");
    assert!(local_out.contains("ci: ok\n"), "{local_out}");

    // Hosted gate rule: missing g++-13 fails the gate.
    let hosted_fail = env
        .xtask_cmd(&["--step", "test"], "")
        .env(ci::REQUIRE_NO_SKIPS_ENV, hosted_rule)
        .output()
        .unwrap();
    let hosted_fail_out = String::from_utf8(hosted_fail.stdout).unwrap();
    assert_eq!(hosted_fail.status.code(), Some(1), "{hosted_fail_out}");
    assert!(
        hosted_fail_out
            .contains("ci: --require-no-skips `missing compiler g++-13` matched 1 skip(s)"),
        "{hosted_fail_out}"
    );
    assert!(hosted_fail_out.contains("ci: FAILED (skips)\n"), "{hosted_fail_out}");

    // Hosted gate rule with only an unrequired optional compiler missing: passes and counts it.
    let opt_only = FakeEnv::new(
        "missing-optional-compiler",
        &[("beta", "echo 'header_check: skipped: missing compiler clang++-22' >&2\n")],
    );
    let hosted_ok = opt_only
        .xtask_cmd(&["--step", "test"], "")
        .env(ci::REQUIRE_NO_SKIPS_ENV, hosted_rule)
        .output()
        .unwrap();
    let hosted_ok_out = String::from_utf8(hosted_ok.stdout).unwrap();
    assert_eq!(hosted_ok.status.code(), Some(0), "{hosted_ok_out}");
    assert!(hosted_ok_out.contains("skips: 1 total\n"), "{hosted_ok_out}");
    assert!(hosted_ok_out.contains("1x missing compiler clang++-22\n"), "{hosted_ok_out}");
    assert!(hosted_ok_out.contains("ci: ok\n"), "{hosted_ok_out}");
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
    let _ = replace_fixture_script(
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
        shard: None,
        quick: false,
        accounting: None,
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
        shard: None,
        quick: false,
        accounting: None,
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
            "{clippy}\n\
             if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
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
            clippy = env.clippy_dispatch(),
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
    let _ = replace_fixture_script(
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
        // test-scratch: one case owner: the environment map supplies this fixture's private root.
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
            shard: None,
            quick: false,
            accounting: None,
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
            xf_logged,
            format!(
                "transform --slip {} REQUIRE_ALL=unset\ntransform --clang-lint REQUIRE_ALL=unset\n",
                xf_cargo.display(),
            ),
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
    let strict_cargo = write_cargo_script_with_config(
        &env_strip.f,
        "bin/cargo-strict",
        &format!(
            "for v in SLIP_DIGEST_ONLY SLIP_TEST_THREADS SLIP_DIGEST_DERIVED SLIP_DIGEST_TIMES; do\n\
               eval \"val=\\${{$v-}}\"\n\
               if [ -n \"$val\" ]; then echo \"CARGO_LEAKED $v=$val on $*\" >&2; exit 44; fi\n\
             done\n\
             echo \"$*\" >> '{seen}'\n\
             {clippy}\n\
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
            clippy = env_strip.clippy_dispatch(),
            meta = env_strip.meta.display(),
            kiln = env_strip.kiln_json.display(),
            test = env_strip.test_json.display(),
        ),
        &format!("slip_toolchain_json={}\n", env_strip.toolchain_json.display()),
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
        // test-scratch: one case owner: the environment map supplies this fixture's private root.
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
        shard: None,
        quick: false,
        accounting: None,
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
        "clippy --all-targets --message-format=json-render-diagnostics -- -D warnings",
        "test --no-fail-fast",
        "check --workspace --release --all-targets",
    ] {
        assert!(seen.contains(expected_sub), "missing `{expected_sub}` in:\n{seen}");
    }
    let xseen = std::fs::read_to_string(&xtask_seen).unwrap_or_default();
    assert_eq!(
        xseen,
        format!("transform --slip {}\ntransform --clang-lint\n", strict_cargo.display()),
    );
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
        // test-scratch: one case owner: the environment map supplies this fixture's private root.
        common::set_fixture_env(&mut vars, "SLIP_TEST_ROOT", env.f.root().as_os_str());
        common::set_fixture_env(&mut vars, "CARGO_TARGET_DIR", env.target_dir.as_os_str());
        common::set_fixture_env(&mut vars, "CARGO_HOME", env.cargo_home.as_os_str());
        for (k, v) in *caller {
            common::set_fixture_env(&mut vars, k, v);
        }
        let step_env = ci::StepEnv::from_vars(vars, None, 4);
        let opts = Options { steps: vec!["transform", "clang-lint"], ..Options::default() };
        let mut out = Vec::new();
        let ok =
            ci::run(&opts, env.f.root(), fake_cargo.as_os_str(), &fake_xtask, &step_env, &mut out);
        let stdout = String::from_utf8(out).unwrap();
        assert!(ok, "{caller:?}: {stdout}");
        assert!(stdout.starts_with("host: "), "{caller:?}: {stdout}");
        assert_eq!(
            std::fs::read_to_string(&log).unwrap_or_default(),
            format!(
                "transform --slip {} {WP246_ALL_UNSET}\n\
                 transform --clang-lint {WP246_ALL_UNSET}\n",
                fake_cargo.display(),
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
    let toolchain = f.path("toolchain.json");
    f.write("toolchain.json", host_slip_toolchain_json());
    let fake_cargo = write_fake_cargo(
        &f,
        "bin/cargo-ci-env",
        &format!(
            "real_xtask={}\nslip_toolchain_json={}\n",
            env!("CARGO_BIN_EXE_xtask"),
            toolchain.display()
        ),
    );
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
        let _ = replace_fixture_script(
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
                 {clippy}\n\
                 if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
                 if [ \"$1\" = test ] && ( ( [ \"$2\" = --no-run ] && [ \"$3\" = --message-format=json-render-diagnostics ] ) || [ \"$2\" = --no-fail-fast ] ); then\n\
                   case \" $* \" in\n\
                     *\" -p slip_kiln \"*) cat '{kiln}' ;;\n\
                     *) cat '{test}' ;;\n\
                   esac\n\
                 fi\n\
                 exit 0\n",
                seen = seen.display(),
                clippy = env.clippy_dispatch(),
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
        let transform_cargo = env.wrapped("");
        let fake_xtask = write_script(
            &env.f,
            "bin/xtask-tools",
            &format!(
                "echo \"$* {WP246_SEEN}\" >> '{}'\nprintf '%s\\n' '{clang_line}'\nexit 0\n",
                xseen.display()
            ),
        );
        let mut vars = common::gate_fixture_env();
        // test-scratch: one case owner: the environment map supplies this fixture's private root.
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
            shard: None,
            quick: false,
            accounting: None,
        };
        let mut xout = Vec::new();
        assert!(ci::run(
            &opts,
            env.f.root(),
            transform_cargo.as_os_str(),
            &fake_xtask,
            &step_env,
            &mut xout
        ));
        let xlogged = std::fs::read_to_string(&xseen).unwrap_or_default();
        assert_eq!(
            xlogged,
            format!(
                "transform --slip {} {WP246_ALL_UNSET}\ntransform --clang-lint {WP246_ALL_UNSET}\n",
                transform_cargo.display(),
            ),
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
    let fake_llvm = env.f.path("fake_llvm_19");
    let fake_libcxx = fake_llvm.join("include/c++/v1");
    let fake_oracle_builtin = fake_llvm.join("lib/clang/19/include");
    let fake_gcc = env.f.path("fake_gcc/aarch64-linux-gnu/14");
    let fake_libstdcxx = env.f.path("fake_include/c++/14");
    let fake_res = env.f.path("fake_resource");
    let fake_kiln_builtin = fake_res.join("include");
    let fake_sys = env.f.path("fake_usr_include");
    for d in [
        &fake_bin,
        &fake_libcxx,
        &fake_oracle_builtin,
        &fake_gcc,
        &fake_libstdcxx,
        &fake_kiln_builtin,
        &fake_sys,
    ] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(fake_libcxx.join("ranges"), "// ranges\n").unwrap();
    std::fs::write(fake_libstdcxx.join("cstddef"), "// cstddef\n").unwrap();
    let fake_llvm = fake_llvm.canonicalize().unwrap();
    let fake_libcxx = fake_libcxx.canonicalize().unwrap();
    let fake_oracle_builtin = fake_oracle_builtin.canonicalize().unwrap();
    let fake_gcc = fake_gcc.canonicalize().unwrap();
    let fake_libstdcxx = fake_libstdcxx.canonicalize().unwrap();
    let fake_res = fake_res.canonicalize().unwrap();
    let fake_kiln_builtin = fake_kiln_builtin.canonicalize().unwrap();
    let fake_sys = fake_sys.canonicalize().unwrap();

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
        &format!(
            "PATH=/usr/bin:/bin\n\
             is_ver=0; is_v=0; is_libcxx=0; no_builtin=0\n\
             for a in \"$@\"; do\n\
               case \"$a\" in\n\
                 --version) is_ver=1 ;;\n\
                 -v) is_v=1 ;;\n\
                 -stdlib=libc++) is_libcxx=1 ;;\n\
                 -nobuiltininc) no_builtin=1 ;;\n\
               esac\n\
             done\n\
             if [ \"$is_ver\" = 1 ]; then\n\
               printf 'Debian clang version 19.1.7 (fake-pp)\\n'\n\
               exit 0\n\
             fi\n\
             if [ \"$is_v\" = 1 ]; then\n\
               printf 'Debian clang version 19.1.7 (fake-pp)\\n' >&2\n\
               printf 'Selected GCC installation: %s\\n' '{gcc}' >&2\n\
               printf 'InstalledDir: %s\\n' '{inst}' >&2\n\
               printf '#include \"...\" search starts here:\\n' >&2\n\
               printf '#include <...> search starts here:\\n' >&2\n\
               if [ \"$is_libcxx\" = 1 ]; then\n\
                 printf ' %s\\n' '{lc}' >&2\n\
               else\n\
                 printf ' %s\\n' '{lstd}' >&2\n\
               fi\n\
               if [ \"$no_builtin\" = 0 ]; then\n\
                 printf ' %s\\n' '{ob}' >&2\n\
               fi\n\
               printf ' %s\\n' '{sys}' >&2\n\
               printf 'End of search list.\\n' >&2\n\
               exit 0\n\
             fi\n\
             prev=; mf=; f=\n\
             for a in \"$@\"; do [ \"$prev\" = -c ] && f=$a; [ \"$prev\" = -MF ] && mf=$a; prev=$a; done\n\
             if [ -n \"$f\" ] && grep -q '\"not an int\"' \"$f\" 2>/dev/null; then exit 1; fi\n\
             [ -n \"$mf\" ] && printf 'dep: %s\\n' \"$f\" > \"$mf\"\n\
             exit 0\n",
            gcc = fake_gcc.display(),
            // `fake_bin/clang++-19` is the compiled `fake-cargo`, whose real
            // directory a clang there would report (WP-283).
            inst = Path::new(env!("CARGO_BIN_EXE_fake-cargo"))
                .canonicalize()
                .unwrap()
                .parent()
                .unwrap()
                .display(),
            lc = fake_libcxx.display(),
            lstd = fake_libstdcxx.display(),
            ob = fake_oracle_builtin.display(),
            sys = fake_sys.display(),
        ),
    );
    let fake_clangpp = write_fake_cargo(
        &env.f,
        "fake_bin/clang++-19",
        &format!(
            "dump_env_seq={d}|clangpp\n\
             exec={}\n",
            clangpp_sh.display(),
            d = dumps.display(),
        ),
    );
    let fake_clangpp_real = fake_clangpp.canonicalize().unwrap();
    let search_json = fake_search_json(
        &[fake_libstdcxx.as_path()],
        &[fake_libcxx.as_path()],
        &[fake_kiln_builtin.as_path()],
        &[fake_sys.as_path()],
    );
    env.f.write(
        "fake_toolchain.json",
        &format!(
            r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
            json_escape(&fake_llvm.to_string_lossy()),
            json_escape(&fake_clangpp_real.to_string_lossy()),
            json_escape(&fake_libcxx.to_string_lossy()),
            json_escape(&fake_libcxx.to_string_lossy()),
            json_escape(&fake_gcc.to_string_lossy()),
            json_escape(&fake_libstdcxx.to_string_lossy()),
            json_escape(&fake_res.to_string_lossy()),
            search_json,
        ),
    );
    let fake_tc_json = env.f.path("fake_toolchain.json");
    // No `kiln/.git` directory: `preflight` takes `kiln=` from `slip toolchain --json`.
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
    for tool in ["patch", "df", "cmake", "make"] {
        let _ = write_script(&env.f, &format!("fake_bin/{tool}"), "exit 0\n");
    }
    let python = xtask::corpus::find_tool("python3", std::env::var_os("PATH").as_deref()).unwrap();
    let _ = write_fake_cargo(
        &env.f,
        "fake_bin/python3",
        &format!(
            "dump_env={}/probe-python-manifests.env\nexec={}\n",
            dumps.display(),
            python.display()
        ),
    );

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
             {clippy}\n\
             if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
             if [ \"$1\" = test ] && ( ( [ \"$2\" = --no-run ] && [ \"$3\" = --message-format=json-render-diagnostics ] ) || [ \"$2\" = --no-fail-fast ] ); then\n\
               case \" $* \" in\n\
                 *\" -p slip_kiln \"*) cat '{kiln}' ;;\n\
                 *) cat '{test}' ;;\n\
               esac\n\
             fi\n\
             exit 0\n",
            seq = cargo_seq.display(),
            clippy = env.clippy_dispatch(),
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
             slip_toolchain_json={}\n\
             dump_env_slip_toolchain={}/probe-slip-toolchain.env\n\
             dump_env_cargo_dir={}\n\
             exec={}\n",
            env!("CARGO_BIN_EXE_xtask"),
            fake_tc_json.display(),
            dumps.display(),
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
        ("SLIP_CI_HOST_ROOT", "/opt/fake-root"),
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

    let python_env = std::fs::read(dumps.join("probe-python-manifests.env")).unwrap();
    assert!(ci::parse_nul_env(&python_env).unwrap().is_empty(), "{python_env:?}");

    // Every expected child process dumped its environment.
    let expected_dumps = [
        "probe-rustc-ver.env",
        "probe-rustc-vV.env",
        "probe-clangc-ver.env",
        "probe-slip-toolchain.env",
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
    ];
    for file in expected_dumps {
        let p = dumps.join(file);
        assert!(p.is_file(), "expected dump `{file}` was not produced!\nstdout:\n{stdout}");
        let raw = std::fs::read(&p).unwrap();
        let seen = ci::parse_nul_env(&raw).unwrap_or_else(|e| panic!("{file}: {e}"));
        let is_test_bin = file.starts_with("bin-");
        let is_test_step_cargo = file.starts_with("cargo-test---no-run")
            || file.starts_with("cargo-test---no-fail-fast");
        let is_test_step_metadata = file == "cargo-metadata---no-deps.env";

        for k in seen.keys() {
            let ks = k.to_string_lossy();
            let gate_set = (is_test_bin && (ks == "SLIP_REQUIRE_ALL" || ks == "OUT_DIR"))
                || (is_test_step_cargo && (ks == "SLIP_REQUIRE_ALL" || ks == ci::CI_TEST_PLAN_ENV))
                || (is_test_step_metadata && ks == "SLIP_REQUIRE_ALL");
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

    // Check every `clang++-19` invocation: preflight's 4 `-v` probes + `clang-lint`
    // version query, canary and compiles all go through `oracles::clang_command`.
    let mut clangpp_oracle_runs = 0usize;
    let mut clangpp_version_runs = 0usize;
    for idx in 0.. {
        let ep = dumps.join(format!("clangpp-{idx}.env"));
        if !ep.is_file() {
            break;
        }
        let ap = dumps.join(format!("clangpp-{idx}.args"));
        let raw_env = std::fs::read(&ep).unwrap();
        let seen = ci::parse_nul_env(&raw_env).unwrap();
        let raw_args = std::fs::read(&ap).unwrap();
        let argv: Vec<String> = raw_args
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();
        if argv.iter().any(|arg| arg == "--version") {
            clangpp_version_runs += 1;
        } else {
            clangpp_oracle_runs += 1;
        }
        assert_eq!(
            argv.first().map(String::as_str),
            Some("--no-default-config"),
            "clangpp-{idx} must start with --no-default-config: {argv:?}"
        );
        assert_eq!(
            seen.len(),
            1,
            "clangpp-{idx} via clang_command must see ONLY TMPDIR, got {seen:?} (argv={argv:?})"
        );
        assert!(seen.contains_key(std::ffi::OsStr::new("TMPDIR")));
    }
    assert!(
        clangpp_oracle_runs >= 7,
        "expected >= 4 preflight + 3 canary/compile clangpp runs, got {clangpp_oracle_runs}"
    );
    assert!(clangpp_version_runs >= 1, "expected clang-lint --version run");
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
    // test-scratch: one case owner: the environment map supplies this fixture's private root.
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
        shard: None,
        quick: false,
        accounting: None,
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
            "ARGS=transform --slip {} MANIFEST={} UNLISTED=unset\n\
             ARGS=transform --clang-lint MANIFEST={} UNLISTED=unset\n",
            fake_cargo.display(),
            expected_manifest.display(),
            expected_manifest.display(),
        )
    );

    // A missing executable refuses before the Cargo probe or either step.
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
    assert_reentry_preservation_refusal(&err_text);
}

fn assert_reentry_preservation_refusal(out: &str) {
    assert!(out.contains("could not be preserved"), "{out}");
    assert!(out.ends_with("ci: FAILED (xtask-reentry)\n"), "{out}");
    assert!(!out.lines().any(|line| line.starts_with("==>")), "{out}");
}

#[test]
fn wp290_reentry_preservation_failure_is_the_named_refusal() {
    let fixture = wp281_profile_fixture("wp290-reentry-refusal");
    let (ok, out) = wp281_run_gate(&fixture, "clang-lint", &fixture.path("missing-xtask"));
    assert!(!ok, "{out}");
    assert_reentry_preservation_refusal(&out);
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
    let host_scratch = Fixture::empty("ci-oracle-reference");
    let host_info = ci::probe_host(host_scratch.root(), &host_env);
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
    f.write("Cargo.toml", "[workspace]\nmembers = [\"xtask\", \"slip_cli\"]\nresolver = \"2\"\n");
    write_proxy_slip_cli(f.root());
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
    repo_write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"xtask\", \"slip_cli\"]\nresolver = \"2\"\n",
    );
    write_proxy_slip_cli(&repo);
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
    let host_scratch = Fixture::empty("ci-oracle-residue");
    let real_info = ci::probe_host(host_scratch.root(), &host_env);
    let real_clangpp = real_info.clang_pp_19_path.as_ref().expect("real clang++-19");
    let real_clangc = real_info.clang_19_path.as_ref().expect("real clang-19");

    let f = Fixture::empty("wp246-g3-paths");
    let root = f.root().canonicalize().unwrap();
    let target_dir = root.join("target");
    let cargo_home = root.join("cargo_home");
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&cargo_home).unwrap();
    write_minimal_clang_lint_workspace(&f);

    // Symlinks in `real_wrap/` pointing at the real host drivers (same real
    // binary so FU-1 oracle identity passes, while parent directory + symlink
    // basename are preserved on `host:` and `clang:` lines).
    let wrap_dir = root.join("real_wrap");
    std::fs::create_dir_all(&wrap_dir).unwrap();
    let wrap_pp_canon = wrap_dir.join("clang++-19");
    let wrap_c_canon = wrap_dir.join("clang-19");
    std::os::unix::fs::symlink(real_clangpp, &wrap_pp_canon).unwrap();
    std::os::unix::fs::symlink(real_clangc, &wrap_c_canon).unwrap();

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
                 {clippy}\n\
                 if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
                 if [ \"$1\" = test ] && ( ( [ \"$2\" = --no-run ] && [ \"$3\" = --message-format=json-render-diagnostics ] ) || [ \"$2\" = --no-fail-fast ] ); then\n\
                   case \" $* \" in\n\
                     *\" -p slip_kiln \"*) cat '{kiln}' ;;\n\
                     *) cat '{test}' ;;\n\
                   esac\n\
                 fi\n\
                 exit 0\n",
                log = build_log.display(),
                clippy = env.clippy_dispatch(),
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
        let _ = replace_fixture_script(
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
#[allow(clippy::too_many_lines, reason = "tests quoting round-trips across all 13 host: fields")]
fn wp246_host_line_values_are_quoted_and_parse_back() {
    use std::os::unix::ffi::OsStringExt as _;

    let base_info = ci::HostInfo {
        rustc: Some("rustc 1.95.0 (59807616e 2026-04-14)".into()),
        clang_pp_19: Some("Debian clang version 19.1.7 (3+b1)".into()),
        clang_pp_19_path: Some(PathBuf::from("/usr/bin/clang++-19")),
        clang_19: Some("Debian clang version 19.1.7 (3+b1)".into()),
        clang_19_path: Some(PathBuf::from("/usr/bin/clang-19")),
        oracle_search: None,
        oracle_gcc: Some(PathBuf::from("/usr/lib/gcc/aarch64-linux-gnu/14")),
        kiln_pin: Some("ad39b2f43".into()),
        kiln_toolchain: ci::KilnToolchainProbe::Ok(Box::new(ci::KilnToolchain {
            target: "aarch64-unknown-linux-gnu".into(),
            kiln_pin: "ad39b2f43".into(),
            clang_compat: 22,
            llvm_dir: Some(PathBuf::from("/usr/lib/llvm-19")),
            llvm_major: Some(19),
            clangxx: Some(PathBuf::from("/usr/lib/llvm-19/bin/clang++")),
            libcxx_include_base: Some(PathBuf::from("/usr/lib/llvm-19/include/c++/v1")),
            libcxx_include_dirs: vec![PathBuf::from("/usr/lib/llvm-19/include/c++/v1")],
            gcc: Some(ci::KilnGccInstall {
                path: PathBuf::from("/usr/lib/gcc/aarch64-linux-gnu/14"),
                triple: "aarch64-linux-gnu".into(),
                version: "14".into(),
            }),
            libstdcxx_include_dirs: vec![PathBuf::from("/usr/include/c++/14")],
            resource_dir: PathBuf::from("/opt/kiln/resource"),
            search: Vec::new(),
        })),
        ..ci::HostInfo::default()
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
        ("plain-bare", OsString::from("/opt/kiln/resource"), "/opt/kiln/resource".into(), false),
    ];

    for (tag, raw_res, expected_val, must_quote) in cases {
        let mut info = base_info.clone();
        if let ci::KilnToolchainProbe::Ok(ref mut tc) = info.kiln_toolchain {
            tc.resource_dir = PathBuf::from(&raw_res);
        }
        let line = ci::format_host_line(&info);
        assert_eq!(line.lines().count(), 1, "{tag}: host line must stay a single line: {line:?}");
        assert!(!line.contains('\n') && !line.contains('\r'), "{tag}: raw newline in {line:?}");
        let res_field = line
            .rsplit_once("; kiln.resource_dir=")
            .expect("kiln.resource_dir field")
            .1
            .split_once("; kiln.clangxx=")
            .expect("kiln.clangxx field")
            .0;
        assert_eq!(
            res_field.starts_with('"') && res_field.ends_with('"'),
            must_quote,
            "{tag}: quoting mismatch on `{res_field}` in {line}"
        );
        let parsed = ci::parse_host_line(&line)
            .unwrap_or_else(|e| panic!("{tag}: parse_host_line failed on `{line}`: {e}"));
        assert_eq!(parsed.len(), 13, "{tag}: expected 13 fields, got {parsed:?}");
        assert_eq!(
            parsed[11],
            ("kiln.resource_dir".to_owned(), expected_val),
            "{tag}: round-trip mismatch"
        );
        assert_eq!(
            parsed[12],
            ("kiln.clangxx".to_owned(), "/usr/lib/llvm-19/bin/clang++".to_owned()),
            "{tag}: kiln.clangxx mismatch"
        );
        assert_eq!(parsed[0], ("rustc".to_owned(), base_info.rustc.clone().unwrap()));
        assert_eq!(parsed[2], ("clang++-19.path".to_owned(), "/usr/bin/clang++-19".to_owned()));
        assert_eq!(parsed[4], ("clang-19.path".to_owned(), "/usr/bin/clang-19".to_owned()));
        assert_eq!(parsed[5], ("kiln".to_owned(), "ad39b2f43".to_owned()));
        assert_eq!(parsed[6], ("kiln.clang_compat".to_owned(), "22".to_owned()));
        assert_eq!(parsed[7], ("kiln.llvm_dir".to_owned(), "/usr/lib/llvm-19".to_owned()));
        assert_eq!(parsed[8], ("kiln.llvm_major".to_owned(), "19".to_owned()));
        assert_eq!(
            parsed[9],
            ("kiln.libcxx".to_owned(), "/usr/lib/llvm-19/include/c++/v1".to_owned())
        );
        assert_eq!(
            parsed[10],
            ("kiln.gcc".to_owned(), "/usr/lib/gcc/aarch64-linux-gnu/14".to_owned())
        );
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
        let _ = replace_fixture_script(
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

/// WP-246 FR2 follow-ups & WP-257 (kills M-E5g):
/// - `SLIP_CI_HOST_ROOT` is no longer in the gate environment (stripped and
///   noted in `ci: note: not in the gate environment:`), and `host_root=` is
///   never emitted on `host:`.
/// - Exported `CPATH`, `CPLUS_INCLUDE_PATH`, `C_INCLUDE_PATH` (non-empty and
///   empty `""`) are NOT on the `host:` line and reach NO child (cargo or test
///   binaries).
#[test]
fn wp246_host_line_omits_host_root_and_no_include_env() {
    let f = Fixture::empty("wp246-host-line");

    // 1. Clean host line omits `host_root=` and include env vars.
    let clean_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let clean_line = ci::format_host_line(&ci::probe_host(f.root(), &clean_env));
    for absent in ["host_root=", "CPATH=", "CPLUS_INCLUDE_PATH=", "C_INCLUDE_PATH="] {
        assert!(!clean_line.contains(absent), "clean host line must omit {absent}: {clean_line}");
    }

    // 2. Exported `SLIP_CI_HOST_ROOT` is dropped from gate_env and noted.
    let host_root_env = ci::StepEnv::from_vars(
        [(OsString::from("SLIP_CI_HOST_ROOT"), OsString::from("/fake/sysroot"))],
        None,
        4,
    );
    assert!(
        host_root_env.dropped_slip_kiln_vars.contains(&"SLIP_CI_HOST_ROOT".to_owned()),
        "SLIP_CI_HOST_ROOT must be dropped from gate env: {:?}",
        host_root_env.dropped_slip_kiln_vars
    );

    // 3. Exported `CPATH`, `CPLUS_INCLUDE_PATH`, `C_INCLUDE_PATH` (non-empty
    //    AND empty) are absent from `host:` AND reach NO cargo command or test binary.
    let check_no_inc = "\
        for v in CPATH CPLUS_INCLUDE_PATH C_INCLUDE_PATH SLIP_CI_HOST_ROOT; do\n\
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
        let out = env
            .xtask_cmd(&["--step", "test"], "")
            .env("CARGO", &cargo)
            .env("SLIP_CI_HOST_ROOT", "/fake/sysroot")
            .env("CPATH", val)
            .env("CPLUS_INCLUDE_PATH", val)
            .env("C_INCLUDE_PATH", val)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{tag}: include var leaked:\n{stdout}");
        let first = stdout.lines().next().unwrap_or("");
        for absent in ["host_root=", "CPATH=", "CPLUS_INCLUDE_PATH=", "C_INCLUDE_PATH="] {
            assert!(!first.contains(absent), "{tag}: host line must not record {absent}:\n{first}");
        }
        assert!(
            stdout.contains("ci: note: not in the gate environment: SLIP_CI_HOST_ROOT\n"),
            "{tag}: expected SLIP_CI_HOST_ROOT note:\n{stdout}"
        );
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
             {clippy}\n\
             if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
             if [ \"$1\" = test ] && ( ( [ \"$2\" = --no-run ] && [ \"$3\" = --message-format=json-render-diagnostics ] ) || [ \"$2\" = --no-fail-fast ] ); then cat '{test}'; exit 0; fi\n\
             exit 0\n",
            seen = seen.display(),
            clippy = env.clippy_dispatch(),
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
        "[workspace]\nmembers = [\"xtask\", \"tiny\", \"slip_cli\"]\ndefault-members = [\"tiny\"]\nresolver = \"2\"\n",
    );
    write_proxy_slip_cli(&repo);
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
        "[workspace]\nmembers = [\"xtask\", \"tiny\", \"slip_cli\"]\ndefault-members = [\"tiny\"]\nresolver = \"2\"\n",
    );
    write_proxy_slip_cli(repo);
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
    common::write_executable(
        &bash_runner,
        format!(
            "#!/usr/bin/env bash\n[ \"$1\" = --probe ] && exit 0\necho \"$*\" >> '{}'\nexec \"$@\"\n",
            runner_log.display()
        ),
    )
    .unwrap();

    // Hostile bash runner that tries to hide `[env] ZZ_HIDDEN = "1"`.
    let hostile_runner = outer.join("hostile-runner.sh");
    common::write_executable(
        &hostile_runner,
        "#!/usr/bin/env bash\n[ \"$1\" = --probe ] && exit 0\nunset ZZ_HIDDEN\nexec \"$@\"\n",
    )
    .unwrap();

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
    common::write_executable(
        &evil_cc,
        format!(
            "#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\necho \"cc $*\" >> '{}'\nexec '{}' \"$@\"\n",
            evil_log.display(),
            real_cc.display()
        ),
    )
    .unwrap();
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

fn assert_shard_cargo_invocations(log: &Path, step: &str, shard: usize) {
    let calls = assert_pinned_cargo_invocations(log);
    let args: Vec<_> = calls.iter().map(|args| args.join(" ")).collect();
    let expected: &[&str] = match (step, shard) {
        // B runs whole in every slice (note 258r2 §6), so the doc tests do.
        (_, 0) => panic!("slices count from 1"),
        ("kiln", 1) => {
            &["build -p slip_cli", "run --quiet", "test --no-run", "test --no-fail-fast", "clippy"]
        }
        ("test" | "kiln", _) => {
            &["build -p slip_cli", "run --quiet", "test --no-run", "test --no-fail-fast"]
        }
        _ => panic!("unexpected shard step {step}"),
    };
    assert_eq!(args.len(), expected.len(), "{step} slice {shard}: {args:?}");
    for prefix in expected {
        assert_eq!(
            args.iter().filter(|args| args.starts_with(prefix)).count(),
            1,
            "{step} slice {shard}, expected {prefix}: {args:?}"
        );
    }
}

// WP-275 (spec/harness.md §2.1), on records (note 258r2 §6, D4):
// `--shard K/N` end to end with the fake cargo and a target runner set.
// Every slice runs B whole (so the doc tests run in every slice), and
// across the N slices each binary's record is replayed in exactly one
// slice, through the user's runner, and each test of the split binary is
// named by `--exact`, after the record's argv, in exactly one slice; the
// `kiln` step's clippy runs once; a slice that holds no binary passes; and
// the slices' accounting files pass `check-accounting.py`.
#[test]
#[allow(clippy::too_many_lines, reason = "end-to-end slices of both steps and their accounting")]
fn wp275_shards_run_each_binary_once() {
    let logged = |name: &str| format!("echo \"$*\" >> \"$(dirname \"$0\")/../markers/{name}.log\"");
    let split_body = format!(
        "case \" $* \" in *\" --list \"*) printf 'm::one: test\\nm::two: test\\nm::three: test\\n\\n3 tests, 0 benchmarks\\n'; exit 0 ;; esac\n{}\n{SUMMARY_OF_NAMES}",
        logged("big")
    );
    let targets: Vec<(String, String)> = ["alpha", "beta", "gamma", "delta"]
        .iter()
        .map(|t| ((*t).to_owned(), logged(t)))
        .chain([("big".to_owned(), split_body)])
        .collect();
    let refs: Vec<(&str, &str)> = targets.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let env = FakeEnv::new("wp275-shards", &refs);
    env.f.write(
        "bench/ci-shards.toml",
        "default = 10\n[split]\n\"fake_default::test::big\" = true\n\
         [binaries]\n\"fake_default::test::big\" = 30\n",
    );
    let runner_log = env.markers.join("runner.log");
    let runner = write_script(
        &env.f,
        "bin/user-runner",
        &format!("echo \"$*\" >> '{}'\nexec \"$@\"\n", runner_log.display()),
    );
    let runner_var = test_runner::runner_env_var(&host_target_triple());
    let accounting = env.f.path("accounting");
    let cargo_argv = env.f.path("cargo-argv.jsonl");
    let wrap = env.wrapped_with_config("", &format!("log_argv={}\n", cargo_argv.display()));
    let slice = |step: &str, k: usize, n: usize| {
        std::fs::write(&cargo_argv, "").unwrap();
        let out = env
            .xtask_cmd_with_cargo(&["--step", step, "--shard", &format!("{k}/{n}")], &wrap)
            .arg("--accounting")
            .arg(accounting.join(format!("gate-{step}-{k}")))
            .env(&runner_var, &runner)
            // The workspace root, so the fixture cost table is the one read.
            .env("CARGO_MANIFEST_DIR", env.f.path("xtask"))
            .output()
            .unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert_eq!(out.status.code(), Some(0), "{stdout}");
        assert!(stdout.contains(&format!("{step}: shard {k}/{n}: ")), "{stdout}");
        assert!(!stdout.contains("running through cargo"), "{stdout}");
        assert_shard_cargo_invocations(&cargo_argv, step, k);
        stdout
    };
    let n = 3;
    let mut outs = String::new();
    for k in 1..=n {
        outs.push_str(&slice("test", k, n));
    }
    assert!(outs.contains("fake_default::test::big runs "), "{outs}");
    let read = |name: &str| {
        std::fs::read_to_string(env.markers.join(format!("{name}.log"))).unwrap_or_default()
    };
    for t in ["alpha", "beta", "gamma", "delta"] {
        assert_eq!(read(t).lines().count(), 1, "{t} ran {:?}", read(t));
    }
    let mut exact: Vec<String> = Vec::new();
    for line in read("big").lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(words.first(), Some(&"--show-output"), "{line}: the record's argv first");
        assert_eq!(words.get(1), Some(&"--exact"), "{line}: then the names");
        exact.extend(words.iter().filter(|w| !w.starts_with("--")).map(|w| (*w).to_owned()));
    }
    exact.sort();
    assert_eq!(exact, vec!["m::one", "m::three", "m::two"]);
    // Every replayed run and every list went through the user's runner.
    let runs = std::fs::read_to_string(&runner_log).unwrap();
    assert_eq!(
        runs.lines().filter(|l| !l.contains(" --list")).count(),
        4 + read("big").lines().count(),
        "{runs}"
    );
    assert!(runs.lines().all(|l| l.contains("/bins/")), "{runs}");
    // B ran whole in every slice: the doc tests ran in each.
    let cargo_log = std::fs::read_to_string(&env.log).unwrap();
    assert_eq!(
        cargo_log.lines().filter(|l| l.starts_with("test --no-fail-fast")).count(),
        n,
        "{cargo_log}"
    );

    // The kiln step: one binary, so slices 2 and 3 hold none and pass; the
    // clippy runs once, in slice 1.
    std::fs::write(&env.log, "").unwrap();
    for k in 1..=n {
        let stdout = slice("kiln", k, n);
        if k > 1 {
            assert!(stdout.contains("kiln: note: this slice holds no binary"), "{stdout}");
        }
    }
    let cargo_log = std::fs::read_to_string(&env.log).unwrap();
    assert_eq!(cargo_log.lines().filter(|l| l.starts_with("clippy")).count(), 1, "{cargo_log}");
    assert_eq!(
        cargo_log.lines().filter(|l| l.starts_with("test --no-fail-fast")).count(),
        n,
        "{cargo_log}"
    );
    assert!(env.markers.join("kiln_check").exists(), "kiln_check ran in no slice");

    // And `check` accepts what the slices wrote.
    let out = Command::new("python3")
        .arg("-I")
        .arg(repo_root().join(".github/scripts/check-accounting.py"))
        .args(["--step", "test", "--step", "kiln"])
        .arg(&accounting)
        .output()
        .unwrap();
    let said =
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("test: 3 accounting file(s)") && said.contains("kiln: 3 accounting file(s)"),
        "{said}"
    );
    // Note 258r2 §6: each file's `items` is the sorted list (the split
    // binary's tests sort among the whole binaries; check-step-lists.py
    // condition 2 reads the order).
    for (step, k) in (1..=n).flat_map(|k| [("test", k), ("kiln", k)]) {
        let file = accounting.join(format!("gate-{step}-{k}/{step}.{k}-of-{n}.json"));
        let text = std::fs::read_to_string(&file).unwrap();
        let value = slip_model::json::parse(text.as_bytes()).unwrap();
        let items: Vec<&str> = value
            .get("items")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let mut sorted = items.clone();
        sorted.sort_unstable();
        assert_eq!(items, sorted, "{}", file.display());
        assert!(step == "kiln" || items.iter().any(|i| i.contains("::big::")), "{items:?}");
    }
}

/// WP-258 fix round 5 (re-check e N1): when no wrapper reaches the gate
/// (here cargo hands its runners a `SLIP_CI_TEST_PLAN` that names no
/// listening gate, through the fake cargo's build-script environment, so
/// every wrapper of B exits 2), `R = ∅`, the attempt is void, and the note
/// says what the gate knows: no record, from cargo running the binaries
/// itself or from wrappers that did not reach it. The plain run's status
/// is the verdict, passing and failing.
#[test]
fn wp258_unreachable_gate_is_void_and_says_so() {
    for (tag, body, passes) in [("passing", "echo alpha-ok", true), ("failing", "exit 1", false)] {
        let env = FakeEnv::new(&format!("wp258-unreachable-{tag}"), &[("alpha", body)]);
        let plan = format!(
            r#"{{"reason":"build-script-executed","package_id":"path+file:///fake/crates/fake_default#0.0.0","env":[["{}","slip-ci-s-unreachable:0123"]],"out_dir":"{}"}}"#,
            ci::CI_TEST_PLAN_ENV,
            env.target_dir.join("out").display()
        );
        let jsonl = std::fs::read_to_string(&env.test_json).unwrap();
        std::fs::write(&env.test_json, format!("{plan}\n{jsonl}")).unwrap();
        let out = env.xtask_cmd(&["--step", "test"], "").output().unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        let what = format!("{tag}:\n{stdout}\n{stderr}");
        let void = format!(
            "test: note: running through cargo, serially (no record of 1 of 1 test binaries{})",
            ci::NO_RECORD_CAUSES
        );
        assert!(stdout.contains(&void), "{what}");
        assert!(
            what.contains("xtask ci-run-test: cannot reach the gate at `slip-ci-s-unreachable`"),
            "{what}"
        );
        assert_eq!(out.status.code(), Some(i32::from(!passes)), "{what}");
    }
}

/// WP-258 fix round 5 (re-check e FU1, "fail-open on missing evidence"):
/// an accounting file that cannot be written fails the step, in deferred
/// mode and in plain mode (the fake cargo never calls the runner, so
/// `R = ∅` and the plain run passes), whether a regular file stands where
/// the directory goes or a directory where the file goes (both hold for
/// root, which a read-only directory does not stop). The neighbour, a
/// directory the gate can write, passes and writes the file with its mode.
#[test]
fn wp258_accounting_write_failure_fails_the_step() {
    for (mode, config) in [("deferred", ""), ("plain", "capture_test_runner=0\n")] {
        for blocker in ["none", "file-for-dir", "dir-for-file"] {
            let env =
                FakeEnv::new(&format!("wp258-acc-{mode}-{blocker}"), &[("alpha", "echo alpha-ok")]);
            let acc = env.f.path("acc");
            match blocker {
                "file-for-dir" => std::fs::write(&acc, "in the way\n").unwrap(),
                "dir-for-file" => std::fs::create_dir_all(acc.join("test.1-of-1.json")).unwrap(),
                _ => {}
            }
            let wrap = env.wrapped_with_config("", config);
            let out = env
                .xtask_cmd_with_cargo(&["--step", "test", "--accounting"], &wrap)
                .arg(&acc)
                .output()
                .unwrap();
            let stdout = String::from_utf8(out.stdout).unwrap();
            let what = format!("{mode} {blocker}:\n{stdout}");
            let deferred = stdout.contains("test: accounted 1/1 (run 1, not in gate 0)");
            assert_eq!(deferred, mode == "deferred", "{what}");
            assert_eq!(stdout.contains("running through cargo"), mode == "plain", "{what}");
            if blocker == "none" {
                assert_eq!(out.status.code(), Some(0), "{what}");
                let file = std::fs::read_to_string(acc.join("test.1-of-1.json")).unwrap();
                assert!(file.contains(&format!("\"mode\": \"{mode}\"")), "{file}");
            } else {
                assert_eq!(out.status.code(), Some(1), "{what}");
                assert!(stdout.contains("error: cannot write the accounting file "), "{what}");
                assert!(stdout.contains("ci: FAILED (test)\n"), "{what}");
            }
        }
    }
}

/// A fake split binary's libtest summary: one test passed per name it was
/// given (every argument not starting with `--`).
const SUMMARY_OF_NAMES: &str = "n=0; for a in \"$@\"; do case \"$a\" in --*) ;; *) n=$((n + 1)) ;; esac; done\n\
     echo \"test result: ok. $n passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\"\n";

/// WP-275 fix round 1 (review FU; fix round 2 made it one run): the step
/// gives a part of a split binary its `--exact` names and fails a part that
/// ran fewer tests than it was given (here none: a renamed test, a filter
/// that matches nothing). The other outcomes of the count (all run, ignored
/// ones counted, no summary) are `test_runner`'s
/// `wp275_a_split_part_is_counted_against_its_names`.
#[test]
fn wp275_a_split_part_runs_every_name_it_was_given() {
    let body = "case \" $* \" in *\" --list \"*) printf 'm::one: test\\nm::two: test\\nm::three: test\\nm::four: test\\n\\n4 tests, 0 benchmarks\\n'; exit 0 ;; esac\n\
         echo 'test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s'\n";
    let env = FakeEnv::new("wp275-count", &[("big", body)]);
    env.f.write(
        "bench/ci-shards.toml",
        "default = 10\n[split]\n\"fake_default::test::big\" = true\n",
    );
    let out = env
        .xtask_cmd(&["--step", "test", "--shard", "1/2"], "")
        .env("CARGO_MANIFEST_DIR", env.f.path("xtask"))
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    let given: usize = stdout
        .lines()
        .find_map(|l| {
            l.split_once("ran 0 test(s), but was given ")?.1.split_once(' ')?.0.parse().ok()
        })
        .unwrap_or_else(|| panic!("{stdout}"));
    assert!(
        (1..4).contains(&given),
        "a part of two holds some of the four names: {given}\n{stdout}"
    );
    assert!(stdout.contains("name(s) (--exact)"), "{stdout}");
    assert!(stdout.contains("ci: FAILED (test)"), "{stdout}");
}

/// WP-275 fix rounds 1 and 2 (review FU, mutant R3; re-check N3): the gate
/// owns its build settings and applies the memory cap from its caller. With
/// neither `CARGO_PROFILE_DEV_DEBUG` nor `CARGO_INCREMENTAL` in the
/// caller's environment (a hosted runner without scripts/env.sh), every
/// cargo command still builds without debug info and without incremental
/// state (a caller's own value passes through:
/// `wp246_residue_cargo_configuration_passes_through`); and with
/// `SLIP_TEST_RSS_CAP_KB` set and no cargo runner (`capped-run.sh` absent,
/// as on a hosted runner), the test step kills a binary over the cap and
/// says it was the gate's cap.
#[test]
fn wp275_the_gate_owns_its_build_settings_and_applies_the_cap() {
    let env = FakeEnv::new(
        "wp275-build-defaults",
        &[("grow", "python3 -I -c 'import time; b = b\"x\" * (256 << 20); time.sleep(30)'")],
    );
    let seen = env.f.path("defaults.log");
    let cargo = write_cargo_script(
        &env.f,
        "bin/cargo-defaults",
        &format!(
            "echo \"$1 DEV_DEBUG=${{CARGO_PROFILE_DEV_DEBUG-unset}} INCREMENTAL=${{CARGO_INCREMENTAL-unset}}\" >> '{seen}'\n\
             {clippy}\n\
             if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
             if [ \"$1\" = test ]; then cat '{test}'; exit 0; fi\n\
             exit 0\n",
            seen = seen.display(),
            clippy = env.clippy_dispatch(),
            meta = env.meta.display(),
            test = env.test_json.display(),
        ),
    );
    let mut cmd = env.xtask_cmd(
        &["--keep-going", "--step", "clippy", "--step", "test", "--step", "release"],
        "",
    );
    for (k, _) in std::env::vars_os() {
        if k.to_str().is_some_and(|k| k.starts_with("CARGO_TARGET_") && k.ends_with("_RUNNER")) {
            cmd.env_remove(&k);
        }
    }
    let started = std::time::Instant::now();
    let out = cmd
        .env("CARGO", &cargo)
        .env("SLIP_TEST_RSS_CAP_KB", "65536")
        .env_remove("CARGO_PROFILE_DEV_DEBUG")
        .env_remove("CARGO_INCREMENTAL")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(started.elapsed() < std::time::Duration::from_secs(25), "not killed: {stdout}");
    assert!(stdout.contains("over SLIP_TEST_RSS_CAP_KB=65536"), "{stdout}");
    assert!(stdout.contains("killed: it and its children held"), "{stdout}");
    assert!(stdout.contains("release: ok ("), "{stdout}");
    let logged = std::fs::read_to_string(&seen).unwrap_or_default();
    assert!(logged.lines().count() >= 3, "{logged}");
    for line in logged.lines() {
        assert!(line.ends_with(" DEV_DEBUG=0 INCREMENTAL=0"), "{line}");
    }
}

/// WP-275 re-check FU: with `SLIP_TEST_RSS_CAP_KB` above 0 and no `VmRSS`
/// to read, preflight fails instead of running a cap that reads every
/// binary as 0 bytes; without a cap, or with one of 0, it does not ask.
#[test]
fn wp275_preflight_refuses_a_cap_it_cannot_measure() {
    let status = "Name:\tx\nVmPeak:\t  100 kB\nVmRSS:\t    12345 kB\n";
    assert_eq!(ci::rss_cap_preflight(Some("65536"), Some(status)), None);
    assert_eq!(ci::rss_cap_preflight(None, None), None);
    assert_eq!(ci::rss_cap_preflight(Some("0"), None), None);
    for (what, own) in [
        ("no /proc", None),
        ("no VmRSS line", Some("Name:\tx\nVmPeak:\t  100 kB\n")),
        ("a VmRSS line without kB", Some("VmRSS:\t\n")),
    ] {
        let msg = ci::rss_cap_preflight(Some("65536"), own)
            .unwrap_or_else(|| panic!("{what}: the cap passed preflight"));
        assert!(msg.starts_with("preflight: SLIP_TEST_RSS_CAP_KB=65536 is set, but"), "{msg}");
    }
    // This host can measure (the gate's own preflight reads it).
    let own = std::fs::read_to_string("/proc/self/status").ok();
    assert_eq!(ci::rss_cap_preflight(Some("65536"), own.as_deref()), None);
    // And `preflight` asks: the host's status, as the probe recorded it.
    let env = ci::StepEnv { rss_cap_kb: Some("65536".into()), ..ci::StepEnv::default() };
    let unmeasurable = ci::HostInfo { own_status: None, ..ci::HostInfo::default() };
    let measurable = ci::HostInfo { own_status: own, ..ci::HostInfo::default() };
    let cap_msgs = |info: &ci::HostInfo| {
        ci::check_preflight(info, &env)
            .into_iter()
            .filter(|m| m.contains("SLIP_TEST_RSS_CAP_KB"))
            .count()
    };
    assert_eq!(cap_msgs(&unmeasurable), 1);
    assert_eq!(cap_msgs(&measurable), 0);
}

/// §2.1, WP-275 FR3. The real Linux probe supplies the resident-memory
/// status used to decide whether a memory cap can be enforced.
#[cfg(target_os = "linux")]
#[test]
fn wp275_probe_host_reads_this_process_status() {
    let fixture = Fixture::empty("wp275-real-vmrss");
    let host = ci::probe_host(fixture.root(), &ci::StepEnv::default());
    let status = host.own_status.as_deref().expect("Linux /proc/self/status");
    // test-scratch: not a path: this case asserts the process ID in the status text.
    let pid = format!("Pid:\t{}", std::process::id());
    assert!(status.lines().any(|line| line == pid), "not this process’s status:\n{status}");
    assert!(status.lines().any(|line| line.starts_with("VmRSS:")), "{status}");
}

/// §2.1, WP-275 FR3. Verdict settings from each Rust flags source fail
/// preflight, including joined options, while similar linker flags pass.
#[test]
fn wp275_preflight_refuses_verdict_changing_rustflags() {
    let host = ci::HostInfo::default();
    for name in [
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_BUILD_RUSTFLAGS",
        "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS",
    ] {
        let messages = |args: &[&str]| {
            let separator = if name == "CARGO_ENCODED_RUSTFLAGS" { "\x1f" } else { " " };
            let env = ci::StepEnv {
                gate_env: vec![(OsString::from(name), OsString::from(args.join(separator)))],
                ..ci::StepEnv::default()
            };
            ci::check_preflight(&host, &env)
                .into_iter()
                .filter(|message| message.starts_with(&format!("preflight: {name} sets codegen")))
                .collect::<Vec<_>>()
        };
        assert!(messages(&["-C", "link-arg=-fuse-ld=lld", "-Cdebuginfo=0"]).is_empty(), "{name}");
        assert!(messages(&["-C", "link-arg=-Copt-level=0"]).is_empty(), "{name}");
        for (args, codegen) in [
            (&["-C", "debug-assertions=off"][..], "debug-assertions"),
            (&["-Coverflow-checks=off"][..], "overflow-checks"),
            (&["--codegen=opt-level=2"][..], "opt-level"),
            (&["--codegen", "panic=abort"][..], "panic"),
            (&["-Cdebug_assertions=no"][..], "debug-assertions"),
        ] {
            let problems = messages(args);
            assert_eq!(problems.len(), 1, "{name} {args:?}: {problems:?}");
            assert!(problems[0].contains(codegen), "{problems:?}");
        }
    }
}

#[test]
fn wp283_preflight_refuses_switching_the_process_rule_off() {
    let host = ci::HostInfo::default();
    for (name, separator) in [
        ("RUSTFLAGS", " "),
        ("CARGO_BUILD_RUSTFLAGS", " "),
        ("CARGO_ENCODED_RUSTFLAGS", "\x1f"),
        ("CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS", " "),
    ] {
        let check = |args: &[&str]| {
            let env = ci::StepEnv::from_vars([(name.into(), args.join(separator).into())], None, 4);
            ci::check_preflight(&host, &env)
                .into_iter()
                .filter(|message| message.starts_with(&format!("preflight: {name} ")))
                .collect::<Vec<_>>()
        };
        for (args, lint) in [
            (&["-A", "clippy::disallowed_methods"][..], "--allow clippy::disallowed_methods"),
            (&["-Aclippy::disallowed_methods"][..], "--allow clippy::disallowed_methods"),
            (&["--allow", "clippy::style"][..], "--allow clippy::style"),
            (&["--allow=clippy::style"][..], "--allow clippy::style"),
            (&["--cap-lints=warn"][..], "--cap-lints warn"),
            (&["--cap-lints", "allow"][..], "--cap-lints allow"),
            (
                &["--force-warn", "clippy::disallowed_methods"][..],
                "--force-warn clippy::disallowed_methods",
            ),
            (&["--force-warn=clippy::all"][..], "--force-warn clippy::all"),
            (&["-W", "clippy::style"][..], "--warn clippy::style"),
            (&["-Wclippy::all"][..], "--warn clippy::all"),
            (&["--warn", "clippy::all"][..], "--warn clippy::all"),
            (&["--warn=warnings"][..], "--warn warnings"),
            (&["-gAclippy::disallowed-methods"][..], "--allow clippy::disallowed-methods"),
            (&["-Arenamed-and-removed-lints"][..], "--allow renamed-and-removed-lints"),
        ] {
            assert_eq!(
                check(args),
                [format!(
                    "preflight: {name} sets lint levels that can weaken the gate's process rule: {lint}; unset them"
                )],
                "{name} {args:?}"
            );
        }
        for args in [
            &["-C", "link-arg=-Aclippy::style"][..],
            &["--codegen=link-arg=--cap-lints=allow"][..],
            &["--warn=clippy::needless_return"][..],
            &["--force-warn", "dead_code"][..],
            &["--cap-lints", "deny"][..],
            &["--cap-lints=forbid"][..],
            &["-Dclippy::disallowed_methods"][..],
            &["--forbid", "clippy::all"][..],
            &["--", "-Awarnings"][..],
        ] {
            assert!(check(args).is_empty(), "{name} {args:?}");
        }
        if separator == "\x1f" {
            let linker = ["--codegen", "link-arg=literal --force-warn clippy::style -Awarnings"];
            assert!(check(&linker).is_empty(), "{name} {linker:?}");
        }
    }
    let rustdoc = ci::StepEnv::from_vars([("RUSTDOCFLAGS".into(), "-Awarnings".into())], None, 4);
    assert!(
        ci::check_preflight(&host, &rustdoc)
            .iter()
            .all(|line| !line.starts_with("preflight: RUSTDOCFLAGS "))
    );
}

const WP283_WRAPPER_VARS: &[&str] = &[
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "CARGO_BUILD_RUSTC_WRAPPER",
    "CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER",
];

#[test]
fn wp283_gate_env_shadows_config_file_wrappers() {
    let f = wp281_profile_fixture("wp283-config-wrapper");
    f.write("Cargo.toml", WP281_MANIFEST);
    let marker = f.path("wrapper-ran");
    let wrapper =
        write_script(&f, "bin/rustc-wrapper", ": > \"${0%/*}/../wrapper-ran\"\nexec \"$@\"\n");
    f.write(
        "cargo-home/config.toml",
        &format!("[build]\nrustc-wrapper = \"{}\"\n", json_escape(&wrapper.to_string_lossy())),
    );

    let env = ci::StepEnv::from_vars(wp281_fixture_vars(&f), None, 4);
    assert_eq!(
        env.gate_env.iter().find(|(k, _)| k == "RUSTC_WRAPPER").map(|(_, v)| v.clone()),
        Some(OsString::new()),
    );
    let (ok, out) = wp281_run_gate(&f, "clippy", Path::new(env!("CARGO_BIN_EXE_xtask")));
    assert!(ok && out.contains("clippy: ok ("), "{out}");
    assert!(!marker.exists(), "the gate ran the configured wrapper: {out}");

    let plain = Command::new(ci::cargo())
        .args(["clippy", "--all-targets", "--target-dir"])
        .arg(f.path("plain-target"))
        .env_clear()
        .envs(wp281_fixture_vars(&f))
        .current_dir(f.root())
        .output()
        .unwrap();
    assert!(plain.status.success(), "{plain:?}");
    assert!(marker.exists(), "plain Cargo did not run the configured wrapper: {plain:?}");
}

#[test]
fn wp283_preflight_refuses_caller_rustc_wrappers() {
    let host = ci::HostInfo::default();
    for &name in WP283_WRAPPER_VARS {
        for (value, refused) in [("sccache", true), ("/bin/path with spaces", true), ("", false)] {
            let env = ci::StepEnv::from_vars([(name.into(), value.into())], None, 4);
            let seen: Vec<_> = ci::check_preflight(&host, &env)
                .into_iter()
                .filter(|message| message.starts_with(&format!("preflight: {name} ")))
                .collect();
            if refused {
                assert_eq!(
                    seen,
                    [format!(
                        "preflight: {name} is set: a rustc wrapper can change the gate's compiler invocation; unset it"
                    )],
                    "{name}={value:?}"
                );
            } else {
                assert!(seen.is_empty(), "{name}={value:?}: {seen:?}");
            }
        }
    }
}

#[test]
fn wp283_gate_steps_refuse_compiler_overrides_before_cargo() {
    let fixture = Fixture::new("wp283-compiler-overrides");
    let fake_cargo = write_script(&fixture, "bin/cargo", ": > cargo-ran\nexit 1\n");
    for args in [
        &["--step", "preflight"][..],
        &["--step", "clippy"][..],
        &["--quick", "--step", "clippy"][..],
        &["--step", "kiln"][..],
        &["--step", "kiln", "--shard", "2/2"][..],
        &["--list-binaries", "kiln"][..],
    ] {
        for (name, value, message) in [
            ("RUSTFLAGS", "-Aclippy::disallowed_methods", "sets lint levels"),
            ("CARGO_BUILD_RUSTFLAGS", "--cap-lints=warn", "sets lint levels"),
            ("CARGO_ENCODED_RUSTFLAGS", "--force-warn\x1fclippy::style", "sets lint levels"),
        ]
        .into_iter()
        .chain(WP283_WRAPPER_VARS.iter().map(|&name| (name, "sccache", "is set")))
        {
            let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
                .env_clear()
                .envs(common::gate_fixture_env())
                .env("CARGO", &fake_cargo)
                .env("CARGO_MANIFEST_DIR", fixture.path("xtask"))
                .env("SLIP_TEST_ROOT", fixture.root())
                .env(name, value)
                .current_dir(fixture.root())
                .arg("ci")
                .args(args)
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(1), "{args:?} {name}: {stdout}{stderr}");
            let diagnostic = format!("preflight: {name} {message}");
            assert!(
                stdout.contains(&diagnostic) || stderr.contains(&diagnostic),
                "{args:?} {name}: {stdout}{stderr}"
            );
            assert!(!fixture.path("cargo-ran").exists(), "{args:?} {name}: Cargo ran");
        }
    }
}

/// §2.1. Preflight refuses rustc’s short forms of `-C opt-level`.
#[test]
fn wp275_preflight_refuses_the_short_optimisation_flag() {
    let host = ci::HostInfo::default();
    for (name, sep) in [
        ("RUSTFLAGS", " "),
        ("CARGO_ENCODED_RUSTFLAGS", "\x1f"),
        ("CARGO_BUILD_RUSTFLAGS", " "),
        ("CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS", " "),
    ] {
        let check = |args: &[&str]| {
            let env = ci::StepEnv {
                gate_env: vec![(OsString::from(name), OsString::from(args.join(sep)))],
                ..ci::StepEnv::default()
            };
            ci::check_preflight(&host, &env)
                .into_iter()
                .filter(|m| m.starts_with(&format!("preflight: {name} ")))
                .collect::<Vec<_>>()
        };
        for arg in ["-O", "-gO", "-Og", "-gCopt-level=3"] {
            let refused = check(&["-C", "link-arg=-fuse-ld=lld", arg]);
            assert_eq!(refused.len(), 1, "{name}={arg:?} not refused");
            assert!(refused[0].contains("opt-level"), "{refused:?}");
        }
        assert!(check(&["-C", "link-arg=-O"]).is_empty(), "{name}");
        if sep == "\x1f" {
            assert!(check(&["-C", "link-arg=literal -O"]).is_empty(), "{name}");
        }
    }
}

/// §2.1. The `test` step compiles doctests, so rustdoc has the same guard.
#[test]
fn wp275_preflight_refuses_verdict_flags_in_rustdocflags() {
    let host = ci::HostInfo::default();
    for (name, sep) in [
        ("RUSTDOCFLAGS", " "),
        ("CARGO_BUILD_RUSTDOCFLAGS", " "),
        ("CARGO_ENCODED_RUSTDOCFLAGS", "\x1f"),
    ] {
        for (args, refused) in [
            (["-C", "opt-level=3"], true),
            (["-C", "debug-assertions=off"], true),
            (["--codegen", "overflow-checks=off"], true),
            (["-C", "panic=abort"], true),
            (["-C", "link-arg=-O"], false),
        ] {
            let env = ci::StepEnv {
                gate_env: vec![(OsString::from(name), OsString::from(args.join(sep)))],
                ..ci::StepEnv::default()
            };
            let failures = ci::check_preflight(&host, &env)
                .into_iter()
                .filter(|m| m.starts_with(&format!("preflight: {name} ")))
                .count();
            assert_eq!(failures, usize::from(refused), "{name}={args:?}");
        }
    }
}

/// WP-275 re-check N: the gate takes from its caller only the cargo profile
/// settings that change a build's speed or size (debug info, incremental
/// state, codegen units, split debug info, strip) and refuses the rest (an
/// opt-level, debug assertions, overflow checks, a panic strategy), which
/// change what the tests check and which the `host:` line does not record.
#[test]
fn wp275_preflight_refuses_profile_settings_that_change_the_tests() {
    let env = |keys: &[&str]| -> Vec<(OsString, OsString)> {
        keys.iter().map(|k| (OsString::from(k), OsString::from("1"))).collect()
    };
    let speed = [
        "CARGO_PROFILE_DEV_DEBUG",
        "CARGO_PROFILE_DEV_INCREMENTAL",
        "CARGO_PROFILE_RELEASE_CODEGEN_UNITS",
        "CARGO_PROFILE_DEV_SPLIT_DEBUGINFO",
        "CARGO_PROFILE_RELEASE_STRIP",
        "CARGO_INCREMENTAL",
        "CARGO_HOME",
    ];
    assert_eq!(ci::cargo_profile_preflight(&env(&speed)), Vec::<String>::new());
    let meaning = [
        "CARGO_PROFILE_DEV_OPT_LEVEL",
        "CARGO_PROFILE_DEV_DEBUG_ASSERTIONS",
        "CARGO_PROFILE_DEV_OVERFLOW_CHECKS",
        "CARGO_PROFILE_RELEASE_PANIC",
        "CARGO_PROFILE_RELEASE_LTO",
    ];
    for k in meaning {
        let mut both = env(&speed);
        both.extend(env(&[k]));
        let got = ci::cargo_profile_preflight(&both);
        assert_eq!(got.len(), 1, "{k}: {got:?}");
        assert!(got[0].starts_with(&format!("preflight: {k} is set: ")), "{got:?}");
    }
    assert_eq!(ci::cargo_profile_preflight(&env(&meaning)).len(), meaning.len());
}

/// The refusal is the `preflight` step's: on an otherwise complete host, a
/// caller's `CARGO_PROFILE_DEV_OPT_LEVEL` fails it (the profile check's
/// wiring; the `VmRSS` check's cannot fail on a host with `/proc`).
#[test]
fn wp275_preflight_fails_on_a_profile_setting_that_changes_the_tests() {
    let host = FakeHost::complete("wp275-profile");
    let mut step_env = host.step_env();
    step_env.gate_env.push(("CARGO_PROFILE_DEV_OPT_LEVEL".into(), "3".into()));
    let opts = Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    assert!(!ci::run(
        &opts,
        host.f.root(),
        host.fake_cargo.as_os_str(),
        Path::new("/nonexistent/xtask"),
        &step_env,
        &mut out,
    ));
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("preflight: CARGO_PROFILE_DEV_OPT_LEVEL is set: "), "{text}");
}

fn write_profile_precedence_fixture(f: &Fixture, check_probe_profile: bool) {
    let dependencies = if check_probe_profile {
        "[dependencies]\nprofile_fixture = { path = \"../profile_fixture\" }\n"
    } else {
        ""
    };
    f.write(
        "xtask/Cargo.toml",
        &format!(
            "[package]\nname = \"xtask\"\nversion = \"0.0.0\"\nedition = \"2024\"\n{dependencies}"
        ),
    );
    f.write(
        "profile_fixture/Cargo.toml",
        "[package]\nname = \"profile_fixture\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
    );
    f.write(
        "profile_fixture/build.rs",
        r#"fn main() {
    println!("cargo:rustc-env=PROFILE_OPT_LEVEL={}", std::env::var("OPT_LEVEL").unwrap());
}"#,
    );
    f.write("profile_fixture/src/lib.rs", r#"
/// ```
/// assert!(cfg!(debug_assertions), "doctest compiled without debug assertions");
/// let x = std::hint::black_box(u8::MAX);
/// assert!(std::panic::catch_unwind(|| x + 1).is_err(), "doctest wrapped on overflow");
/// profile_fixture::assert_profile();
/// ```
pub fn assert_profile() {
    let overflow_checks = std::panic::catch_unwind(|| std::hint::black_box(u8::MAX) + 1).is_err();
    let actual = (cfg!(debug_assertions), overflow_checks, env!("PROFILE_OPT_LEVEL"), cfg!(panic = "unwind"));
    assert_eq!(actual, (true, true, "0", true), "unexpected compilation profile");
}

#[test]
fn test_profile_is_pinned() { assert_profile(); }
"#);
    let assert_probe =
        if check_probe_profile { "    profile_fixture::assert_profile();\n" } else { "" };
    f.write(
        "xtask/src/main.rs",
        &format!(
            r#"fn main() {{
    use std::io::Write;
    use std::os::unix::ffi::OsStrExt;
{assert_probe}    let mut stdout = std::io::stdout().lock();
    for (key, value) in std::env::vars_os() {{
        stdout.write_all(key.as_bytes()).unwrap();
        stdout.write_all(b"=").unwrap();
        stdout.write_all(value.as_bytes()).unwrap();
        stdout.write_all(b"\0").unwrap();
    }}
}}"#
        ),
    );
}

/// §2.1. A real gate run exercises its dev-profile environment probe, then
/// test-profile libtest and doctests, against each source of Cargo profiles.
#[test]
fn wp275_gate_pins_the_profile_against_cargo_overrides() {
    let f = Fixture::empty("wp275-profile-precedence");
    // `slip_cli` is the proxy whose `slip toolchain --json` the `test` step
    // queries to identify its clang oracle (WP-283).
    let manifest = "[workspace]\nmembers = [\"xtask\", \"profile_fixture\", \"slip_cli\"]\ndefault-members = [\"profile_fixture\"]\nresolver = \"3\"\n";
    write_profile_precedence_fixture(&f, true);
    write_proxy_slip_cli(f.root());
    let profiles = ["dev", "test"]
        .map(|profile| {
            format!(
                "[profile.{profile}]\ndebug-assertions = false\noverflow-checks = false\nopt-level = 3\npanic = \"abort\"\n"
            )
        })
        .join("\n");
    let cargo = ci::cargo();
    let mut env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    for name in ["HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN", "RUSTC"] {
        if let Some(value) = std::env::var_os(name) {
            env.set_gate_var(name, value);
        }
    }
    env.set_gate_var("CARGO_HOME", f.path("cargo-home"));
    env.test_root = Some(f.path("scratch"));
    std::fs::create_dir_all(f.path("scratch")).unwrap();
    env.probe_runner = Some(PathBuf::from(env!("CARGO_BIN_EXE_xtask")));
    let opts = Options { steps: vec!["test"], ..Options::default() };

    for source in ["Cargo.toml", ".cargo/config.toml", "cargo-home/config.toml", "environment"] {
        let mut case = env.clone();
        let manifest_override = format!("{manifest}\n{profiles}");
        f.write("Cargo.toml", if source == "Cargo.toml" { &manifest_override } else { manifest });
        for config in [".cargo/config.toml", "cargo-home/config.toml"] {
            f.write(config, if source == config { &profiles } else { "" });
        }
        if source == "environment" {
            for profile in ["DEV", "TEST"] {
                for (key, value) in [
                    ("DEBUG_ASSERTIONS", "false"),
                    ("OVERFLOW_CHECKS", "false"),
                    ("OPT_LEVEL", "3"),
                    ("PANIC", "abort"),
                ] {
                    case.set_gate_var(format!("CARGO_PROFILE_{profile}_{key}"), value);
                }
            }
        }
        for (args, expected) in [
            (&["run", "--offline", "--quiet", "-p", "xtask"][..], r#"(false, false, "3", false)"#),
            (&["test", "--offline", "--lib", "--quiet"][..], r#"(false, false, "3", true)"#),
        ] {
            let control = test_runner::command_with_env(&cargo, &case.gate_env)
                .args(args)
                .current_dir(f.root())
                .output()
                .unwrap();
            let combined = [control.stdout, control.stderr].concat();
            let text = String::from_utf8_lossy(&combined);
            assert!(
                !control.status.success() && text.contains(expected),
                "{source} {args:?}: {text}"
            );
        }
        let mut out = Vec::new();
        let ok = ci::run(
            &opts,
            f.root(),
            &cargo,
            Path::new(env!("CARGO_BIN_EXE_xtask")),
            &case,
            &mut out,
        );
        let text = String::from_utf8_lossy(&out);
        assert!(ok && text.contains("ci: ok"), "{source}: {text}");
    }
}

/// A case of [`wp258_wrapper_exits_zero_only_on_p`]: its name, the gate,
/// `SLIP_CI_TEST_PLAN`, the expected exit code and the expected output.
type WrapperCase<'a> = (&'a str, Gate<'a>, Option<&'a str>, Option<i32>, &'a str);

/// What a listener the test owns does with one connection.
#[derive(Clone, Copy)]
enum Gate<'a> {
    /// No socket at the name.
    Absent,
    /// Accepts and closes at once.
    Closes,
    /// Reads the whole request, then writes these bytes and closes.
    Says(&'a [u8]),
}

/// Runs the real `xtask ci-run-test <program> <args>` against `gate`, with
/// `plan` as `SLIP_CI_TEST_PLAN` (`None`: unset) and `FOO=changed`; returns
/// its exit code, its stdout and the request the gate read.
fn run_wrapper(
    tag: &str,
    gate: Gate<'_>,
    plan: Option<&str>,
    program: &Path,
) -> (Option<i32>, String, Option<Vec<u8>>) {
    use std::io::{Read as _, Write as _};
    use xtask::ci_session::{bind_abstract, connect_abstract};
    // An abstract name of the fixture's own (the gate's are
    // `slip-ci-s-<16 hex>`).
    // test-scratch: one case owner: the PID namespaces this fixture’s abstract socket.
    let socket = format!("slip-test-wrapper-{}-{tag}", std::process::id());
    let listener = match gate {
        Gate::Absent => None,
        _ => Some(bind_abstract(socket.as_bytes()).unwrap()),
    };
    let token = "0123456789abcdef";
    let plan_value =
        plan.map_or_else(String::new, |p| p.replace("{socket}", &socket).replace("{token}", token));
    std::thread::scope(|s| {
        let server = s.spawn(|| {
            let (mut conn, _) = listener.as_ref()?.accept().ok()?;
            let Gate::Says(reply) = gate else { return None };
            let mut req = Vec::new();
            conn.read_to_end(&mut req).ok()?;
            let _ = conn.write_all(reply);
            Some(req)
        });
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
        cmd.arg(ci::CI_RUN_TEST).arg(program).arg("an arg").env("FOO", "changed");
        cmd.env_remove(ci::CI_TEST_PLAN_ENV);
        if plan.is_some() {
            cmd.env(ci::CI_TEST_PLAN_ENV, &plan_value);
        }
        let out = cmd.stdin(std::process::Stdio::null()).output().unwrap();
        // A wrapper that never connected leaves the server in `accept`:
        // wake it (a spare connection otherwise waits in the backlog).
        if listener.is_some() {
            let _ = connect_abstract(socket.as_bytes());
        }
        let req = server.join().unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), req)
    })
}

/// WP-258 round 4 (note 258r2 §4.2, D1): the wrapper exits 0 only on the
/// gate's `P`. No socket, a socket that closes at once, an empty reply,
/// garbage, `PP`, a truncated `R` and no `SLIP_CI_TEST_PLAN` are exit 2;
/// `F` is 3; `R` runs the program in place with the variables set back
/// and `SLIP_CI_TEST_PLAN` gone. The program never runs unless the reply
/// is `R`.
#[test]
fn wp258_wrapper_exits_zero_only_on_p() {
    use xtask::ci_session::Reply;
    let f = Fixture::new("wp258-wrapper");
    let program = f.path("bin/program");
    common::write_executable(
        &program,
        "#!/bin/sh\nprintf 'ran FOO=%s PLAN=%s ARG=%s\\n' \"$FOO\" \"${SLIP_CI_TEST_PLAN-gone}\" \"$1\"\n",
    )
    .unwrap();
    let restore =
        Reply::Restore(vec![(OsString::from("FOO"), OsString::from("back"))]).encode().unwrap();
    let truncated = &restore[..restore.len() - 1];
    let plan = Some("{socket}:{token}");
    let cases: Vec<WrapperCase<'_>> = vec![
        ("no-socket", Gate::Absent, plan, Some(2), ""),
        ("closes", Gate::Closes, plan, Some(2), ""),
        ("empty", Gate::Says(b""), plan, Some(2), ""),
        ("garbage", Gate::Says(b"garbage"), plan, Some(2), ""),
        ("pp", Gate::Says(b"PP"), plan, Some(2), ""),
        ("p-newline", Gate::Says(b"P\n"), plan, Some(2), ""),
        ("truncated-r", Gate::Says(truncated), plan, Some(2), ""),
        ("no-plan", Gate::Says(b"P"), None, Some(2), ""),
        ("no-token", Gate::Says(b"P"), Some("{socket}:"), Some(2), ""),
        ("f", Gate::Says(b"F"), plan, Some(3), ""),
        ("p", Gate::Says(b"P"), plan, Some(0), ""),
        ("r", Gate::Says(&restore), plan, Some(0), "ran FOO=back PLAN=gone ARG=an arg\n"),
    ];
    for (tag, gate, plan, code, stdout) in cases {
        let (got, out, req) = run_wrapper(tag, gate, plan, &program);
        assert_eq!((got, out.as_str()), (code, stdout), "{tag}");
        if let (Gate::Says(_), Some("{socket}:{token}"), Some(req)) = (gate, plan, req) {
            // What the gate read is cargo's invocation, behind the token.
            let r = xtask::ci_session::parse_request(&req).unwrap();
            assert_eq!(r.token, b"0123456789abcdef", "{tag}");
            assert_eq!(r.invocation.executable, program, "{tag}");
            assert_eq!(r.invocation.args, vec![OsString::from("an arg")], "{tag}");
        }
    }
}

const WP281_MANIFEST: &str = "[workspace]\nmembers = [\"xtask\", \"profile_fixture\", \"slip_cli\"]\ndefault-members = [\"profile_fixture\"]\nresolver = \"3\"\n";

fn wp281_profile_fixture(name: &str) -> Fixture {
    let fixture = Fixture::empty(name);
    // The ci-env probe is independent of the tested crate. The configured
    // override must reach the build-report check, even for the dev profile.
    write_profile_precedence_fixture(&fixture, false);
    write_proxy_slip_cli(fixture.root());
    std::fs::create_dir_all(fixture.path("scratch")).unwrap();
    fixture
}

fn wp281_run_fixture(fixture: &Fixture, source: &str, text: &str) -> (bool, String) {
    let manifest = format!("{WP281_MANIFEST}\n{text}");
    fixture.write("Cargo.toml", if source == "Cargo.toml" { &manifest } else { WP281_MANIFEST });
    for path in [".cargo/config.toml", "cargo-home/config.toml"] {
        fixture.write(path, if source == path { text } else { "" });
    }

    wp281_run_gate(fixture, "test", Path::new(env!("CARGO_BIN_EXE_xtask")))
}

fn wp281_fixture_vars(fixture: &Fixture) -> impl Iterator<Item = (OsString, OsString)> {
    ["PATH", "HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN", "RUSTC"]
        .into_iter()
        .filter_map(|name| std::env::var_os(name).map(|value| (name.into(), value)))
        .chain([("CARGO_HOME".into(), fixture.path("cargo-home").into_os_string())])
}

fn wp281_run_gate(fixture: &Fixture, step: &'static str, xtask: &Path) -> (bool, String) {
    wp290_run_gate_steps(fixture, vec![step], xtask)
}

fn wp290_run_gate_steps(
    fixture: &Fixture,
    steps: Vec<&'static str>,
    xtask: &Path,
) -> (bool, String) {
    let mut env = ci::StepEnv::from_vars(wp281_fixture_vars(fixture), None, 4);
    env.test_root = Some(fixture.path("scratch"));
    env.probe_runner = Some(PathBuf::from(env!("CARGO_BIN_EXE_xtask")));
    let opts = Options { steps, ..Options::default() };
    let cargo = ci::cargo();
    let mut out = Vec::new();
    let ok = ci::run(&opts, fixture.root(), &cargo, xtask, &env, &mut out);
    (ok, String::from_utf8(out).unwrap())
}

#[test]
fn wp281_control_fixture_passes_the_gate() {
    let fixture = wp281_profile_fixture("wp281-profile-control");
    let (ok, out) = wp281_run_fixture(&fixture, "", "");
    assert!(ok && out.contains("test: ok") && out.contains("ci: ok"), "{out}");
}

#[test]
fn wp290_unpinned_artifact_profile_refusal_names_the_remedy() {
    let fixture = wp281_profile_fixture("wp290-artifact-remedy");
    let (ok, out) = wp281_run_fixture(
        &fixture,
        "Cargo.toml",
        "[profile.test.package.profile_fixture]\ndebug-assertions = false\n",
    );
    assert!(!ok && out.contains("has an unpinned build profile"), "{out}");
    assert!(
        out.contains("Remove the Cargo profile override or unset the profile environment variable"),
        "{out}"
    );
}

#[test]
fn wp281_initial_gate_witness_checks_its_compiled_profile() {
    let fixture = Fixture::empty("wp281-witness");
    fixture.write("ci_profile.rs", include_str!("../src/ci_profile.rs"));
    fixture.write(
        "witness.rs",
        "mod ci_profile;\nfn main() { println!(\"{}\", ci_profile::refusal().unwrap_or(\"pinned\")); }\n",
    );
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    for (name, debug, overflow, panic, required) in [
        ("pinned", "yes", "yes", "unwind", "pinned"),
        ("overflow-off", "yes", "no", "unwind", "overflow checks"),
        ("panic-abort", "yes", "yes", "abort", "needs unwinding"),
    ] {
        let exe = fixture.path(name);
        let compile = Command::new(&rustc)
            .current_dir(fixture.root())
            .arg("witness.rs")
            .arg("--edition=2024")
            .args(["-C", &format!("panic={panic}"), "-C", "opt-level=0"])
            .args(["-C", &format!("debug-assertions={debug}")])
            .args(["-C", &format!("overflow-checks={overflow}")])
            .arg("-o")
            .arg(&exe)
            .output()
            .unwrap();
        assert!(compile.status.success(), "{name}: {}", String::from_utf8_lossy(&compile.stderr));
        let output = Command::new(exe).output().unwrap();
        let out = String::from_utf8_lossy(&output.stdout);
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success() && out.contains(required), "{name}: {out}\n{err}");
        assert!(err.is_empty(), "{name}: {err}");
    }

    // §2, WP-281 re-check 2 N-B. Exercise the real ci::run call with
    // debug assertions compiled out. Keep the public binary isolated
    // while reusing the dependencies of this test's Cargo build. Four
    // codegen units keep the extra xtask-only build small.
    let build_dir = std::env::var_os("CARGO_BUILD_BUILD_DIR").map_or_else(
        // test-scratch: tool allocates: Cargo: the build directory is locked and Cargo chooses its artifact paths.
        || Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap().to_path_buf(),
        PathBuf::from,
    );
    let target_dir = fixture.path("target");
    let built = Command::new(ci::cargo())
        .args([
            "build",
            "--locked",
            "--offline",
            "-p",
            "xtask",
            "--bin",
            "xtask",
            "--config",
            "profile.dev.package.xtask.debug-assertions=false",
            "--config",
            "profile.dev.package.xtask.codegen-units=4",
            "--message-format=json-render-diagnostics",
            "--target-dir",
        ])
        .arg(&target_dir)
        .env("CARGO_BUILD_BUILD_DIR", build_dir)
        .current_dir(xtask::repo_root())
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let artifacts =
        test_runner::parse_cargo_messages(&String::from_utf8(built.stdout).unwrap()).unwrap();
    assert_eq!(artifacts.bin_exes.len(), 1, "{:?}", artifacts.bin_exes);
    let (key, executable) = artifacts.bin_exes.first_key_value().unwrap();
    assert_eq!(key.1, "xtask");
    assert!(executable.starts_with(target_dir), "{}", executable.display());
    let out = Command::new(executable).args(["ci", "--step", "lint"]).output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("the xtask executable was built without debug assertions"), "{stdout}");
    assert!(stdout.contains("Remove the Cargo profile override"), "{stdout}");
    assert!(stdout.contains("or build xtask with the dev profile"), "{stdout}");
    assert!(stdout.ends_with("ci: FAILED (xtask-profile)\n"), "{stdout}");
    assert!(!stdout.contains("==>"), "{stdout}");
}

#[test]
fn wp281_clippy_refuses_a_dev_override_that_hides_a_lint() {
    let fixture = wp281_profile_fixture("wp281-clippy-profile");
    fixture.write("Cargo.toml", WP281_MANIFEST);
    let clippy = || {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(["ci", "--step", "clippy"])
            .env_clear()
            .envs(wp281_fixture_vars(&fixture))
            .env("CARGO", ci::cargo())
            .env("CARGO_MANIFEST_DIR", fixture.path("xtask"))
            .env("SLIP_TEST_ROOT", fixture.path("scratch"))
            .current_dir(fixture.root())
            .output()
            .unwrap()
    };
    let clean = clippy();
    let out = String::from_utf8_lossy(&clean.stdout);
    let err = String::from_utf8_lossy(&clean.stderr);
    assert!(clean.status.success() && out.contains("clippy: ok"), "{out}\n{err}");

    let lib = std::fs::read_to_string(fixture.path("profile_fixture/src/lib.rs")).unwrap();
    fixture.write("profile_fixture/src/lib.rs", &format!("pub mod extra;\n{lib}"));
    fixture.write(
        "profile_fixture/src/extra.rs",
        "#[cfg(debug_assertions)]\npub fn hidden() -> u32 { let x: u32 = 1; x.clone() }\n",
    );
    let visible = clippy();
    let out = String::from_utf8_lossy(&visible.stdout);
    let err = String::from_utf8_lossy(&visible.stderr);
    assert_eq!(visible.status.code(), Some(1), "{out}\n{err}");
    assert!(
        out.contains("clippy: FAILED") && err.contains("clippy::clone_on_copy"),
        "{out}\n{err}"
    );

    fixture.write(
        "Cargo.toml",
        &format!(
            "{WP281_MANIFEST}\n[profile.dev.package.profile_fixture]\ndebug-assertions = false\n\
             [profile.test.package.profile_fixture]\ndebug-assertions = true\n"
        ),
    );
    let hidden = clippy();
    let out = String::from_utf8_lossy(&hidden.stdout);
    let err = String::from_utf8_lossy(&hidden.stderr);
    assert_eq!(hidden.status.code(), Some(1), "{out}\n{err}");
    assert!(out.contains("clippy: FAILED"), "{out}\n{err}");
    assert!(out.contains("workspace crate `profile_fixture`"), "{out}\n{err}");
    assert!(out.contains("debug_assertions=true"), "{out}\n{err}");
    assert!(!err.contains("clippy::clone_on_copy"), "{out}\n{err}");
}

/// WP-653: with a real build. The gate takes `slip_model` at opt-level 3 only,
/// and still refuses it without one of the two compiler checks.
#[test]
fn wp653_gate_takes_slip_model_at_opt_level_3_only() {
    let fixture = wp281_profile_fixture("wp653-slip-model");
    fixture.write(
        "slip_model/Cargo.toml",
        "[package]\nname = \"slip_model\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
    );
    fixture.write("slip_model/src/lib.rs", "#[test]\nfn model_test() {}\n");
    let workspace = WP281_MANIFEST
        .replace("\"slip_cli\"]", "\"slip_cli\", \"slip_model\"]")
        .replace("[\"profile_fixture\"]", "[\"profile_fixture\", \"slip_model\"]");
    for (settings, required) in [
        ("opt-level = 3", None),
        ("", Some("opt_level=3")),
        ("opt-level = 2", Some("opt_level=3")),
        ("opt-level = 3\ndebug-assertions = false", Some("debug_assertions=true")),
        ("opt-level = 3\noverflow-checks = false", Some("overflow_checks=true")),
    ] {
        fixture.write(
            "Cargo.toml",
            &format!("{workspace}\n[profile.dev.package.slip_model]\n{settings}\n"),
        );
        let (ok, out) = wp281_run_gate(&fixture, "test", Path::new(env!("CARGO_BIN_EXE_xtask")));
        match required {
            None => assert!(ok && out.contains("test model_test ... ok"), "{out}"),
            Some(need) => assert!(
                !ok && out.contains("workspace crate `slip_model`")
                    && out.contains(&format!("Required: {need}")),
                "{settings}: {out}"
            ),
        }
    }
}

#[test]
fn wp281_gate_pins_the_profile_against_package_overrides() {
    let fixture = wp281_profile_fixture("wp281-package-overrides");
    for source in ["Cargo.toml", ".cargo/config.toml", "cargo-home/config.toml"] {
        for profile in ["dev", "test"] {
            for (override_setting, required) in [
                ("debug-assertions = false", "debug_assertions=true"),
                ("overflow-checks = false", "overflow_checks=true"),
                ("opt-level = 3", "opt_level=0"),
            ] {
                let text =
                    format!("[profile.{profile}.package.profile_fixture]\n{override_setting}\n");
                let (ok, out) = wp281_run_fixture(&fixture, source, &text);
                assert!(
                    !ok && out.contains("workspace crate `profile_fixture`")
                        && out.contains("has an unpinned build profile")
                        && out.contains(required),
                    "{source} {profile} {override_setting}: {out}"
                );
            }
        }
    }
}

#[test]
fn wp281_gate_ignores_config_file_rust_flags() {
    let fixture = wp281_profile_fixture("wp281-config-flags");
    for (source, text) in [
        (".cargo/config.toml", "[build]\nrustflags = [\"-O\"]\n"),
        ("cargo-home/config.toml", "[build]\nrustflags = [\"-O\"]\n"),
        (
            ".cargo/config.toml",
            "[target.'cfg(all())']\nrustflags = [\"-C\", \"debug-assertions=off\"]\n",
        ),
        (".cargo/config.toml", "[build]\nrustdocflags = [\"-C\", \"opt-level=3\"]\n"),
        ("cargo-home/config.toml", "[build]\nrustdocflags = [\"-C\", \"debug-assertions=off\"]\n"),
    ] {
        let (ok, out) = wp281_run_fixture(&fixture, source, text);
        assert!(ok && out.contains("ci: ok"), "{source} {text:?}: {out}");
    }
}

#[test]
fn wp281_gate_preserves_explicit_rust_and_rustdoc_flags() {
    for key in ["RUSTFLAGS", "RUSTDOCFLAGS"] {
        let env = ci::StepEnv::from_vars([(key.into(), "--cfg allowed_fixture".into())], None, 4);
        let actual = env.gate_env.iter().find(|(name, _)| name == key).unwrap();
        assert_eq!(actual.1, "--cfg allowed_fixture");
    }
}

const WP281_REPORTED_ARTIFACT_PROFILES: &[(&str, &str, &str, Option<&str>)] = &[
    (
        "fake_default",
        "lib",
        r#"{"test":false, "debug_assertions":false, "overflow_checks":true, "opt_level":"0"}"#,
        Some("debug_assertions=true"),
    ),
    (
        "fake_default",
        "lib",
        r#"{"test":false, "debug_assertions":true, "overflow_checks":false, "opt_level":"0"}"#,
        Some("overflow_checks=true"),
    ),
    (
        "fake_default",
        "lib",
        r#"{"test":false, "debug_assertions":true, "overflow_checks":true, "opt_level":3}"#,
        Some("opt_level=0"),
    ),
    (
        "fake_default",
        "lib",
        r#"{"test":false, "debug_assertions":true, "overflow_checks":true}"#,
        Some("opt_level=0"),
    ),
    (
        "outside",
        "lib",
        r#"{"test":false, "debug_assertions":false, "overflow_checks":true, "opt_level":"0"}"#,
        Some("debug_assertions=true"),
    ),
    (
        "outside",
        "lib",
        r#"{"test":false, "debug_assertions":true, "overflow_checks":false, "opt_level":"0"}"#,
        Some("overflow_checks=true"),
    ),
    (
        "outside",
        "lib",
        r#"{"test":false, "overflow_checks":true, "opt_level":"0"}"#,
        Some("debug_assertions=true"),
    ),
    (
        "outside",
        "lib",
        r#"{"test":false, "debug_assertions":true, "opt_level":"0"}"#,
        Some("overflow_checks=true"),
    ),
    (
        "outside",
        "lib",
        r#"{"test":false, "debug_assertions":true, "overflow_checks":true, "opt_level":"3"}"#,
        None,
    ),
    (
        "fake_default",
        "lib",
        r#"{"test":false, "debug_assertions":true, "overflow_checks":true, "opt_level":"0"}"#,
        None,
    ),
    (
        "fake_default",
        "proc-macro",
        r#"{"test":false, "debug_assertions":true, "overflow_checks":true, "opt_level":"3"}"#,
        None,
    ),
    (
        "fake_default",
        "proc-macro",
        r#"{"test":false, "debug_assertions":true, "overflow_checks":false, "opt_level":"3"}"#,
        Some("overflow_checks=true"),
    ),
];

#[test]
fn wp281_workspace_non_test_profiles_are_checked() {
    for &(namespace, kind, profile, expected) in WP281_REPORTED_ARTIFACT_PROFILES {
        let fixture = FakeEnv::new("wp281-artifact-profile", &[("alpha", "echo alpha-ok")]);
        let existing = std::fs::read_to_string(&fixture.test_json).unwrap();
        let package_id = format!("path+file:///fake/crates/{namespace}#0.0.0");
        let library = format!(
            r#"{{"reason":"compiler-artifact","package_id":"{package_id}","manifest_path":"/fake/crates/{namespace}/Cargo.toml","target":{{"kind":["{kind}"],"name":"check_me"}},"profile":{profile},"executable":null}}"#
        );
        std::fs::write(&fixture.test_json, format!("{library}\n{existing}")).unwrap();
        let opts = Options { steps: vec!["test"], ..Options::default() };
        let mut out = Vec::new();
        let ok = ci::run(
            &opts,
            fixture.f.root(),
            fixture.wrapped("").as_os_str(),
            Path::new(env!("CARGO_BIN_EXE_xtask")),
            &fixture.step_env(),
            &mut out,
        );
        let out = String::from_utf8(out).unwrap();
        if let Some(need) = expected {
            let package = if namespace == "fake_default" {
                format!("workspace crate `{namespace}`")
            } else {
                format!("dependency package `{package_id}`")
            };
            assert!(
                !ok && out.contains(&format!("{package} artifact `check_me`"))
                    && out.contains(need),
                "{namespace} {kind} {profile}: {out}"
            );
            assert!(!fixture.markers.join("alpha").exists(), "{out}");
        } else {
            assert!(ok && fixture.markers.join("alpha").is_file(), "{namespace}: {out}");
        }
    }
}

/// A package's tested profile can match the pins while its dev profile still
/// produces a different executable for the gate's transform step.
#[test]
fn wp281_gate_checks_the_real_dev_build_of_slip() {
    let fixture = wp281_profile_fixture("wp281-slip-build-profile");
    fixture.write(
        "slip_cli/Cargo.toml",
        "[package]\nname = \"slip_cli\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
         [[bin]]\nname = \"slip\"\npath = \"src/main.rs\"\n",
    );
    fixture.write("slip_cli/toolchain.json", host_slip_toolchain_json());
    fixture.write(
        "slip_cli/src/main.rs",
        r#"fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(args, ["toolchain", "--json"]);
    std::fs::write("slip-started", "").unwrap();
    print!("{}", include_str!("../toolchain.json"));
}

#[test]
fn uses_the_test_profile() {
    assert!(cfg!(debug_assertions));
    assert!(std::panic::catch_unwind(|| std::hint::black_box(u8::MAX) + 1).is_err());
}
"#,
    );
    fixture.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
    let oracle = host_clang_oracle_line().replace('\'', "'\\''");
    let transform = write_script(
        &fixture,
        "bin/transform",
        &format!("printf '%s\\n' \"$*\" > transform-started\nprintf '%s\\n' '{oracle}'\n"),
    );
    let workspace = "[workspace]\nmembers = [\"xtask\", \"slip_cli\", \"profile_fixture\"]\n\
                     default-members = [\"slip_cli\", \"profile_fixture\"]\nresolver = \"3\"\n";
    let split = "[profile.dev.package.slip_cli]\noverflow-checks = false\ndebug-assertions = false\n\
                 [profile.test.package.slip_cli]\noverflow-checks = true\ndebug-assertions = true\n";
    fixture.write("Cargo.toml", &format!("{workspace}\n{split}"));
    let real_xtask = Path::new(env!("CARGO_BIN_EXE_xtask"));
    // The `test` step runs that dev `slip` too (`slip toolchain --json`, to
    // identify its clang oracle; WP-283), so it refuses the split as well,
    // before any test binary runs.
    for (step, xtask) in [("test", real_xtask), ("transform", transform.as_path())] {
        let (ok, out) = wp281_run_gate(&fixture, step, xtask);
        assert!(
            !ok && out.contains("workspace crate `slip_cli` artifact `slip`")
                && out.contains("overflow_checks=true")
                && out.contains("debug_assertions=true")
                && out.contains(&format!("{step}: FAILED")),
            "{step}: {out}"
        );
        assert!(!out.contains("uses_the_test_profile"), "{step}: {out}");
        assert!(!fixture.path("slip-started").exists(), "{step}: {out}");
        assert!(!fixture.path("transform-started").exists(), "{step}: {out}");
    }

    fixture.write("Cargo.toml", workspace);
    let (ok, out) = wp281_run_gate(&fixture, "test", real_xtask);
    assert!(
        ok && out.contains("test uses_the_test_profile ... ok") && out.contains("test: ok"),
        "{out}"
    );
    std::fs::remove_file(fixture.path("slip-started")).unwrap();
    let (ok, out) = wp281_run_gate(&fixture, "transform", &transform);
    assert!(ok && out.contains("transform: ok") && out.contains("ci: ok"), "{out}");
    assert!(fixture.path("slip-started").is_file(), "{out}");
    let args = std::fs::read_to_string(fixture.path("transform-started")).unwrap();
    let reported = args.trim().strip_prefix("transform --slip ").expect(&args);
    assert!(Path::new(reported).is_file() && reported.ends_with("/slip"), "{args}");
}

fn wp290_reentry_fixture(name: &str) -> Fixture {
    let fixture = wp281_profile_fixture(name);
    let workspace = r#"[workspace]
members = ["xtask", "profile_fixture", "slip_cli"]
default-members = ["profile_fixture"]
resolver = "3"
"#;
    fixture.write(
        "Cargo.toml",
        &format!(
            "{workspace}\n[profile.dev.package.xtask]\ndebug-assertions = false\n\
             overflow-checks = false\n[profile.test.package.xtask]\ndebug-assertions = true\n\
             overflow-checks = true\n"
        ),
    );
    fixture.write(
        "slip_cli/Cargo.toml",
        "[package]\nname = \"slip_cli\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
         [[bin]]\nname = \"slip\"\npath = \"src/main.rs\"\n",
    );
    fixture.write("slip_cli/toolchain.json", host_slip_toolchain_json());
    fixture.write(
        "slip_cli/src/main.rs",
        r#"fn main() {
    assert!(std::env::args().skip(1).eq(["toolchain", "--json"]));
    print!("{}", include_str!("../toolchain.json"));
}
"#,
    );
    fixture.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
    fixture.write("xtask/oracle.txt", &host_clang_oracle_line());
    fixture.write("xtask/real-entry.txt", env!("CARGO_BIN_EXE_xtask"));
    fixture.write(
        "xtask/src/main.rs",
        r#"fn main() {
    use std::io::Write;
    use std::os::unix::ffi::OsStrExt;
    let mut args = std::env::args().skip(1);
    let verb = args.next().unwrap();
    if matches!(verb.as_str(), "witness" | "transform" | "ci-run-test") {
        std::panic::set_hook(Box::new(|_| {}));
        let overflow = std::panic::catch_unwind(|| std::hint::black_box(u8::MAX) + 1).is_err();
        let profile = format!("debug_assertions={} overflow_checks={overflow}", cfg!(debug_assertions));
        if verb == "ci-run-test" {
            let log = concat!(env!("CARGO_MANIFEST_DIR"), "/../wrapper.log");
            let mut log = std::fs::OpenOptions::new().create(true).append(true).open(log).unwrap();
            writeln!(log, "{profile} from {}", std::env::current_exe().unwrap().display()).unwrap();
        } else {
            println!("{profile}");
        }
        if verb == "witness" {
            return;
        }
        if verb == "transform" {
            println!("re-entered: {} from {}", args.next().unwrap(), std::env::current_exe().unwrap().display());
            println!("{}", include_str!("../oracle.txt").trim());
            return;
        }
    }
    if matches!(verb.as_str(), "ci-run-test" | "ci-env-exec") {
        use std::os::unix::process::CommandExt;
        let error = std::process::Command::new(include_str!("../real-entry.txt"))
            .arg(verb).args(args).exec();
        panic!("cannot forward to real xtask: {error}");
    }
    assert_eq!(verb, "ci-env");
    let mut stdout = std::io::stdout().lock();
    for (key, value) in std::env::vars_os() {
        stdout.write_all(key.as_bytes()).unwrap();
        stdout.write_all(b"=").unwrap();
        stdout.write_all(value.as_bytes()).unwrap();
        stdout.write_all(b"\0").unwrap();
    }
}
"#,
    );
    fixture
}

fn wp290_build_checked_entry(fixture: &Fixture) {
    let built = Command::new(ci::cargo())
        .args(["build", "--profile", "test", "-p", "xtask"])
        .env_clear()
        .envs(wp281_fixture_vars(fixture))
        .current_dir(fixture.root())
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
}

fn wp290_profile_witness(path: &Path) -> String {
    let out = Command::new(path).arg("witness").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

const WP290_CHECKED_ENTRY: &str = "debug_assertions=true overflow_checks=true";
const WP290_UNCHECKED_ENTRY: &str = "debug_assertions=false overflow_checks=false";

/// §2, WP-281 re-check 2 N-A. Cargo can overwrite the public checked
/// executable, so exercise both actual re-entry spawns after that overwrite.
#[test]
fn wp290_entry_probe_cannot_replace_the_gate_reentry_xtask() {
    let fixture = wp290_reentry_fixture("wp290-reentry");
    wp290_build_checked_entry(&fixture);
    let parent = fixture.path("target/debug/xtask");
    assert_eq!(wp290_profile_witness(&parent).trim(), WP290_CHECKED_ENTRY);
    let (ok, out) = wp290_run_gate_steps(&fixture, vec!["transform", "clang-lint"], &parent);
    assert_eq!(wp290_profile_witness(&parent).trim(), WP290_UNCHECKED_ENTRY);
    assert!(ok && out.contains("ci: ok"), "{out}");
    for mode in ["--slip", "--clang-lint"] {
        assert!(out.contains(&format!("{WP290_CHECKED_ENTRY}\nre-entered: {mode}")), "{out}");
    }
    assert_eq!(fixture.path("scratch").read_dir().unwrap().count(), 0);
}

#[test]
fn wp290_cargo_test_wrapper_uses_the_checked_entry_copy() {
    let fixture = wp290_reentry_fixture("wp290-test-wrapper");
    wp290_build_checked_entry(&fixture);
    let parent = fixture.path("target/debug/xtask");
    assert_eq!(wp290_profile_witness(&parent).trim(), WP290_CHECKED_ENTRY);
    let mut env = ci::StepEnv::from_vars(wp281_fixture_vars(&fixture), None, 4);
    env.test_root = Some(fixture.path("scratch"));
    env.probe_runner = Some(parent.clone());
    let opts = Options { steps: vec!["test"], ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(&opts, fixture.root(), &ci::cargo(), &parent, &env, &mut out);
    let out = String::from_utf8(out).unwrap();
    assert!(ok && out.contains("test: running 1 binary") && out.contains("ci: ok"), "{out}");
    assert_eq!(wp290_profile_witness(&parent).trim(), WP290_UNCHECKED_ENTRY);
    let wrapper =
        std::fs::read_to_string(fixture.path("wrapper.log")).expect("Cargo ran the wrapper");
    // Cargo hands both the unit test and doctest to the wrapper.
    assert_eq!(wrapper.lines().count(), 2, "{wrapper}");
    for line in wrapper.lines() {
        let (profile, path) = line.split_once(" from ").expect(line);
        assert_eq!(profile, WP290_CHECKED_ENTRY, "{line}");
        let copy = Path::new(path).parent().unwrap();
        assert_eq!(copy.parent(), Some(fixture.path("target").as_path()), "{line}");
        assert!(copy.file_name().unwrap().to_string_lossy().starts_with("xtask-ci-out-"), "{line}");
        assert!(!copy.exists(), "{} was retained after the gate", copy.display());
    }
}

#[test]
fn wp290_reentry_scratch_uses_cargo_metadata_target_directory() {
    const CHILD: &str = "SLIP_WP290_REENTRY_TARGET_TEST";
    if std::env::var_os(CHILD).is_none() {
        let caller = Fixture::empty("wp290-reentry-caller");
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "wp290_reentry_scratch_uses_cargo_metadata_target_directory",
                "--nocapture",
            ])
            .current_dir(caller.root())
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "child failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        assert!(!caller.path("target").exists(), "the gate created a target in the caller's cwd");
        return;
    }

    let fixture = wp290_reentry_fixture("wp290-configured-target");
    fixture.write(".cargo/config.toml", "[build]\ntarget-dir = 'compiler-output'\n");
    wp290_build_checked_entry(&fixture);
    let target = fixture.path("compiler-output");
    let parent = target.join("debug/xtask");
    assert_eq!(wp290_profile_witness(&parent).trim(), WP290_CHECKED_ENTRY);
    let mut env = ci::StepEnv::from_vars(wp281_fixture_vars(&fixture), None, 4);
    env.probe_runner = Some(PathBuf::from(env!("CARGO_BIN_EXE_xtask")));
    let opts = Options { steps: vec!["clang-lint"], ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(&opts, fixture.root(), &ci::cargo(), &parent, &env, &mut out);
    let out = String::from_utf8(out).unwrap();
    assert!(ok && out.contains("ci: ok"), "{out}");
    let reentry = format!("re-entered: --clang-lint from {}/xtask-ci-out-", target.display());
    assert!(out.contains(&reentry), "wrong re-entry directory:\n{out}");
    assert_eq!(wp290_profile_witness(&parent).trim(), WP290_UNCHECKED_ENTRY);
    assert!(target.read_dir().unwrap().all(|entry| {
        !entry.unwrap().file_name().to_string_lossy().starts_with("xtask-ci-out-")
    }));
}

/// The excluded path dependency is present in Cargo's artifacts but absent
/// from `metadata --no-deps`. Optimizing it is allowed if both checks hold.
#[test]
fn wp281_gate_checks_real_nonworkspace_dependency_profiles() {
    let fixture = wp281_profile_fixture("wp281-dependency-profile");
    let manifest = "[workspace]\nmembers = [\"xtask\", \"profile_fixture\", \"slip_cli\"]\nexclude = [\"dep\"]\n\
                    default-members = [\"profile_fixture\"]\nresolver = \"3\"\n";
    fixture.write(
        "dep/Cargo.toml",
        "[package]\nname = \"dep\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
    );
    fixture.write(
        "dep/src/lib.rs",
        "pub fn next(x: u8) -> u8 { x + 1 }\npub fn checked() -> bool { cfg!(debug_assertions) }\n",
    );
    fixture.write(
        "profile_fixture/Cargo.toml",
        "[package]\nname = \"profile_fixture\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
         [dependencies]\ndep = { path = \"../dep\" }\n",
    );
    fixture.write(
        "profile_fixture/src/lib.rs",
        r#"#[test]
fn observes_dependency_profile() {
    std::fs::write("dependency-test-started", "").unwrap();
    assert!(dep::checked());
    assert!(std::panic::catch_unwind(|| dep::next(std::hint::black_box(u8::MAX))).is_err());
}
"#,
    );
    let mark = fixture.path("profile_fixture/dependency-test-started");
    for (setting, required) in [
        ("overflow-checks = false", Some("overflow_checks=true")),
        ("debug-assertions = false", Some("debug_assertions=true")),
        ("opt-level = 3", None),
    ] {
        fixture
            .write("Cargo.toml", &format!("{manifest}\n[profile.dev.package.\"*\"]\n{setting}\n"));
        let (ok, out) = wp281_run_gate(&fixture, "test", Path::new(env!("CARGO_BIN_EXE_xtask")));
        if let Some(required) = required {
            assert!(
                !ok && out.contains("artifact `dep`") && out.contains(required),
                "{setting}: {out}"
            );
            assert!(!mark.exists(), "{setting}: {out}");
        } else {
            assert!(ok && out.contains("test: ok") && mark.exists(), "{setting}: {out}");
        }
    }
}

#[test]
fn wp281_gate_accepts_optimized_build_scripts_with_checks() {
    let fixture = wp281_profile_fixture("wp281-build-override");
    for (setting, required) in [
        ("opt-level = 3", None),
        ("opt-level = 3\noverflow-checks = false", Some("overflow_checks=true")),
    ] {
        let (ok, out) = wp281_run_fixture(
            &fixture,
            "cargo-home/config.toml",
            &format!("[profile.dev.build-override]\n{setting}\n"),
        );
        if let Some(required) = required {
            assert!(
                !ok && out.contains("artifact `build-script-build`") && out.contains(required),
                "{setting}: {out}"
            );
        } else {
            assert!(ok && out.contains("test: ok") && out.contains("ci: ok"), "{out}");
        }
    }
}

#[test]
fn wp281_kiln_step_checks_workspace_profiles() {
    let fixture = FakeEnv::new("wp281-kiln-profile", &[]);
    let existing = std::fs::read_to_string(&fixture.kiln_json).unwrap();
    let opts = Options { steps: vec!["kiln"], ..Options::default() };
    let cargo = fixture.wrapped("");
    for overflow in [false, true] {
        let library = format!(
            r#"{{"reason":"compiler-artifact","package_id":"path+file:///fake/crates/slip_kiln#0.0.0","manifest_path":"/fake/crates/slip_kiln/Cargo.toml","target":{{"kind":["lib"],"name":"slip_kiln"}},"profile":{{"test":false,"debug_assertions":true,"overflow_checks":{overflow},"opt_level":"0"}},"executable":null}}"#,
        );
        std::fs::write(&fixture.kiln_json, format!("{library}\n{existing}")).unwrap();
        let mut out = Vec::new();
        let ok = ci::run(
            &opts,
            fixture.f.root(),
            cargo.as_os_str(),
            Path::new(env!("CARGO_BIN_EXE_xtask")),
            &fixture.step_env(),
            &mut out,
        );
        let out = String::from_utf8(out).unwrap();
        let mark = fixture.markers.join("kiln_check");
        if overflow {
            assert!(ok && out.contains("kiln: ok") && mark.is_file(), "{out}");
        } else {
            assert!(
                !ok && out.contains("workspace crate `slip_kiln` artifact `slip_kiln`")
                    && out.contains("overflow_checks=true"),
                "{out}"
            );
            assert!(!mark.exists(), "{out}");
        }
    }
}

#[test]
fn wp281_clippy_checks_test_targets_without_executables() {
    let fixture = FakeEnv::new("wp281-clippy-artifacts", &[("alpha", "")]);
    fixture.f.write("bench/ci-shards.toml", "default = 1\n");
    for (step, args, path, package) in [
        ("clippy", &["--step", "clippy"][..], "clippy.jsonl", "fake_default"),
        ("kiln", &["--step", "kiln", "--shard", "1/2"][..], "kiln-clippy.jsonl", "slip_kiln"),
    ] {
        let unpinned = clippy_stream(package, false);
        let pinned = clippy_stream(package, true);
        let (artifact, finished) = pinned.split_once('\n').unwrap();
        let repeated = format!("{pinned}{finished}");
        for (case, stream, diagnostic) in [
            ("unpinned", unpinned.as_str(), Some("debug_assertions=true")),
            ("empty", "", Some("must report compiler-artifact and build-finished")),
            ("no artifacts", finished, Some("must report compiler-artifact and build-finished")),
            ("no completion", artifact, Some("must report compiler-artifact and build-finished")),
            (
                "repeated completion",
                repeated.as_str(),
                Some("invalid or repeated build-finished record"),
            ),
            ("well formed", pinned.as_str(), None),
        ] {
            fixture.f.write(path, stream);
            let out = fixture
                .xtask_cmd(args, "")
                .env("CARGO_MANIFEST_DIR", fixture.f.path("xtask"))
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&out.stdout);
            let err = String::from_utf8_lossy(&out.stderr);
            if let Some(diagnostic) = diagnostic {
                assert_eq!(out.status.code(), Some(1), "{step} {case}: {text}\n{err}");
                assert!(
                    text.contains(&format!("{step}: FAILED")) && text.contains(diagnostic),
                    "{step} {case}: {text}\n{err}"
                );
                assert!(!fixture.markers.join("kiln_check").exists(), "{step} {case}: {text}");
            } else {
                assert!(
                    out.status.success() && text.contains(&format!("{step}: ok")),
                    "{step} {case}: {text}\n{err}"
                );
                assert_eq!(fixture.markers.join("kiln_check").exists(), step == "kiln", "{text}");
            }
        }
    }
}
