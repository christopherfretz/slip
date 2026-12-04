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
    if [ \"$1\" = test ] && [ \"$2\" = --no-run ]; then\n\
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
    test_runner::target_triple(&|name| {
        (matches!(name, "PATH" | "RUSTC" | "HOME" | "CARGO_HOME") || name.starts_with("RUSTUP_"))
            .then(|| std::env::var_os(name))
            .flatten()
    })
    .expect("host rustc -vV triple")
}

/// Creates a new executable shell script at `rel` inside `f` using
/// `OpenOptions::create_new(true)` (Design 257r §0 / §6 item 9): refuses to
/// overwrite an existing file or follow a symlink, so a test can never open a
/// symlink to the host compiler for writing.
fn write_script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    use std::io::Write as _;
    let full = format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}");
    let path = f.path(rel);
    assert!(
        std::fs::symlink_metadata(&path).is_err(),
        "write_script refuses to overwrite existing path or symlink (§0 test hygiene): {}",
        path.display()
    );
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .unwrap_or_else(|e| panic!("create_new {}: {e}", path.display()));
    file.write_all(full.as_bytes()).unwrap();
    drop(file);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&path);
    path
}

/// Replaces an existing regular (non-symlink) stub script inside `f` by
/// asserting it is not a symlink, unlinking it, and creating a fresh script via
/// `write_script` (`create_new`).
fn replace_fixture_script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    let path = f.path(rel);
    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        assert!(
            !meta.file_type().is_symlink(),
            "replace_fixture_script refuses to replace a symlink (§0 test hygiene): {}",
            path.display()
        );
        std::fs::remove_file(&path).unwrap();
    }
    write_script(f, rel, body)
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
    write_cargo_script_with_config(f, rel, body, "")
}

fn write_cargo_script_with_config(f: &Fixture, rel: &str, body: &str, config: &str) -> PathBuf {
    let inner = write_script(f, &format!("{rel}.sh"), body);
    write_fake_cargo(
        f,
        rel,
        &format!("real_xtask={}\nexec={}\n{config}", env!("CARGO_BIN_EXE_xtask"), inner.display()),
    )
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("workspace root")
}

/// Queries the real `slip toolchain --json` once in the host's clean gate env
/// so `FakeEnv` and real-host tests can read the host toolchain without
/// hardcoding host architecture or paths.
fn host_slip_toolchain_json() -> &'static str {
    static CACHED: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CACHED.get_or_init(|| {
        let env = ci::StepEnv::from_process();
        let cargo = env.cargo();
        let mut cmd = test_runner::command_with_env(&cargo, &env.gate_env);
        cmd.args([
            "run",
            "--quiet",
            "--package",
            "slip_cli",
            "--bin",
            "slip",
            "--",
            "toolchain",
            "--json",
        ])
        .current_dir(repo_root());
        let out = cmd.output().expect("run real slip toolchain --json");
        assert!(
            out.status.success(),
            "real slip toolchain --json failed ({}):\nstdout: {}\nstderr: {}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).expect("UTF-8 slip toolchain JSON")
    })
}

/// Returns Kiln's own selected `clangxx` driver path on the real host from
/// `slip toolchain --json` (never hardcoded).
fn host_kiln_clangxx() -> PathBuf {
    let tc = ci::parse_kiln_toolchain_json(host_slip_toolchain_json().as_bytes())
        .expect("parse host slip toolchain JSON");
    tc.clangxx.expect("host Kiln must select an LLVM installation with clang++")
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
        let mut env = ci::StepEnv::isolated(std::env::var_os("PATH"));
        for (k, v) in std::env::vars_os() {
            if let Some(ks) = k.to_str()
                && (matches!(ks, "RUSTC" | "HOME") || ks.starts_with("RUSTUP_"))
            {
                env.set_gate_var(k, v);
            }
        }
        env.set_gate_var("SLIP_TEST_ROOT", self.f.root().as_os_str());
        env.set_gate_var("CARGO_TARGET_DIR", self.target_dir.as_os_str());
        env.set_gate_var("CARGO_HOME", self.cargo_home.as_os_str());
        env.test_root = Some(self.f.root().to_path_buf());
        env.cargo_target_dir = Some(self.target_dir.clone());
        env.cargo_home = Some(self.cargo_home.clone());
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
                 slip_toolchain_json={}\n\
                 exec={}\n\
                 env.FAKE_CARGO_LOG={}\n\
                 env.FAKE_CARGO_FAIL={fail}\n\
                 env.FAKE_CARGO_META={}\n\
                 env.FAKE_CARGO_TEST_JSON={}\n\
                 env.FAKE_CARGO_KILN_JSON={}\n",
                env!("CARGO_BIN_EXE_xtask"),
                self.toolchain_json.display(),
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
        replace_fixture_script(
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
    assert_eq!(
        std::fs::read_to_string(&env.xtask_log).unwrap(),
        format!("transform --slip {}\n", wrap.display()),
    );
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
    let xtask2 = env2.fake_xtask("");
    let opts = Options { steps: vec!["test"], keep_going: false, ..Options::default() };
    let step_env2 = env2.step_env();
    let mut buf = Vec::new();
    let ok = ci::run(&opts, env2.f.root(), wrap2.as_os_str(), &xtask2, &step_env2, &mut buf);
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
    let xtask = env.fake_xtask("");
    let opts = Options { steps: vec!["test"], keep_going: false, ..Options::default() };
    let mut buf = Vec::new();
    let ok = ci::run(&opts, env.f.root(), wrap.as_os_str(), &xtask, &step_env, &mut buf);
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
        expected_tests: None,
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

fn fake_search_json(
    def_cxx: &[&Path],
    lc_cxx: &[&Path],
    builtins: &[&Path],
    sys: &[&Path],
) -> String {
    let arr = |dirs: &[&Path]| -> String {
        dirs.iter()
            .map(|d| format!("\"{}\"", json_escape(&d.to_string_lossy())))
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut def_with: Vec<&Path> = def_cxx.to_vec();
    def_with.extend_from_slice(builtins);
    def_with.extend_from_slice(sys);
    let mut def_without: Vec<&Path> = def_cxx.to_vec();
    def_without.extend_from_slice(sys);
    let mut lc_with: Vec<&Path> = lc_cxx.to_vec();
    lc_with.extend_from_slice(builtins);
    lc_with.extend_from_slice(sys);
    let mut lc_without: Vec<&Path> = lc_cxx.to_vec();
    lc_without.extend_from_slice(sys);
    format!(
        r#"[{{"flags":[],"quote":[],"angled":[{dw}]}},{{"flags":["-nobuiltininc"],"quote":[],"angled":[{dwo}]}},{{"flags":["-stdlib=libc++"],"quote":[],"angled":[{lw}]}},{{"flags":["-stdlib=libc++","-nobuiltininc"],"quote":[],"angled":[{lwo}]}}]"#,
        dw = arr(&def_with),
        dwo = arr(&def_without),
        lw = arr(&lc_with),
        lwo = arr(&lc_without),
    )
}

/// Hermetic fake host (`fake_bin/` + `fake_root/` + `kiln/.git/HEAD`) for
/// testing `preflight` and the `host:` banner without depending on the real
/// host's toolchains.
struct FakeHost {
    f: Fixture,
    bin_dir: PathBuf,
    clangxx_path: PathBuf,
    llvm_dir: PathBuf,
    libcxx_dir: PathBuf,
    gcc_dir: PathBuf,
    libstdcxx_dir: PathBuf,
    resource_dir: PathBuf,
    kiln_builtin_22: PathBuf,
    kiln_builtin: PathBuf,
    sys_dir: PathBuf,
    toolchain_json: PathBuf,
    fake_cargo: PathBuf,
}

impl FakeHost {
    #[allow(clippy::too_many_lines, reason = "constructs complete hermetic fake toolchain fixture")]
    fn complete(tag: &str) -> Self {
        let f = Fixture::new(tag);
        let bin_dir = f.path("fake_bin");
        let llvm_dir = f.path("fake_llvm_19");
        let libcxx_dir = llvm_dir.join("include/c++/v1");
        let oracle_builtin = llvm_dir.join("lib/clang/19/include");
        let gcc_dir = f.path("fake_gcc/aarch64-linux-gnu/14");
        let libstdcxx_dir = f.path("fake_include/c++/14");
        let resource_dir = f.path("fake_resource");
        let kiln_builtin_22 = resource_dir.join("include-clang22");
        let kiln_builtin = resource_dir.join("include");
        let sys_dir = f.path("fake_usr_include");
        for d in [
            &bin_dir,
            &libcxx_dir,
            &oracle_builtin,
            &gcc_dir,
            &libstdcxx_dir,
            &kiln_builtin_22,
            &kiln_builtin,
            &sys_dir,
        ] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(libcxx_dir.join("ranges"), "// ranges\n").unwrap();
        std::fs::write(libstdcxx_dir.join("cstddef"), "// cstddef\n").unwrap();

        let llvm_dir = llvm_dir.canonicalize().unwrap();
        let libcxx_dir = libcxx_dir.canonicalize().unwrap();
        let oracle_builtin = oracle_builtin.canonicalize().unwrap();
        let gcc_dir = gcc_dir.canonicalize().unwrap();
        let libstdcxx_dir = libstdcxx_dir.canonicalize().unwrap();
        let resource_dir = resource_dir.canonicalize().unwrap();
        let kiln_builtin_22 = kiln_builtin_22.canonicalize().unwrap();
        let kiln_builtin = kiln_builtin.canonicalize().unwrap();
        let sys_dir = sys_dir.canonicalize().unwrap();

        let stub = |rel: &str, out: &str| {
            let _ = write_script(&f, rel, &format!("echo '{out}'\nexit 0\n"));
        };
        stub("fake_bin/rustc", "rustc 1.95.0 (fake12345 2026-04-14)");
        // Distinct outputs, so the `host:` line shows each field comes from
        // its own probe (WP-240 N-F). Uses only POSIX shell builtins so it runs
        // under `oracles::clang_command`'s `env_clear()` (no `PATH`).
        let clangxx_path = write_script(
            &f,
            "fake_bin/clang++-19",
            &format!(
                "is_libcxx=0; no_builtin=0; is_ver=0\n\
                 for a in \"$@\"; do\n\
                   case \"$a\" in\n\
                     --version) is_ver=1 ;;\n\
                     -stdlib=libc++) is_libcxx=1 ;;\n\
                     -nobuiltininc) no_builtin=1 ;;\n\
                   esac\n\
                 done\n\
                 if [ \"$is_ver\" = 1 ]; then\n\
                   printf 'Debian clang version 19.1.7 (fake clang++-19)\\n'\n\
                   exit 0\n\
                 fi\n\
                 printf 'Debian clang version 19.1.7 (fake clang++-19)\\n' >&2\n\
                 printf 'Selected GCC installation: %s\\n' '{gcc}' >&2\n\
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
                 exit 0\n",
                gcc = gcc_dir.display(),
                lc = libcxx_dir.display(),
                lstd = libstdcxx_dir.display(),
                ob = oracle_builtin.display(),
                sys = sys_dir.display(),
            ),
        )
        .canonicalize()
        .unwrap();
        stub("fake_bin/clang-19", "Debian clang version 19.1.7 (fake clang-19)");
        stub("fake_bin/patch", "GNU patch 2.7.6");
        stub("fake_bin/df", "df (GNU coreutils) 9.4");
        stub("fake_bin/git", "git version 2.47.0");
        stub("fake_bin/python3", "Python 3.13.0");
        stub("fake_bin/cmake", "cmake version 3.31.6");
        stub("fake_bin/make", "GNU Make 4.4.1");

        f.write("kiln/.git/HEAD", "7445c40de03c917f23084128f8ce0601d7d8dfc2\n");

        let search_json = fake_search_json(
            &[libstdcxx_dir.as_path()],
            &[libcxx_dir.as_path()],
            &[kiln_builtin_22.as_path(), kiln_builtin.as_path()],
            &[sys_dir.as_path()],
        );
        let tc_json_text = format!(
            r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
            json_escape(&llvm_dir.to_string_lossy()),
            json_escape(&clangxx_path.to_string_lossy()),
            json_escape(&libcxx_dir.to_string_lossy()),
            json_escape(&libcxx_dir.to_string_lossy()),
            json_escape(&gcc_dir.to_string_lossy()),
            json_escape(&libstdcxx_dir.to_string_lossy()),
            json_escape(&resource_dir.to_string_lossy()),
            search_json,
        );
        f.write("toolchain.json", &tc_json_text);
        let toolchain_json = f.path("toolchain.json");
        let fake_cargo = write_fake_cargo(
            &f,
            "fake_cargo",
            &format!(
                "real_xtask={}\nslip_toolchain_json={}\n",
                env!("CARGO_BIN_EXE_xtask"),
                toolchain_json.display(),
            ),
        );

        Self {
            f,
            bin_dir,
            clangxx_path,
            llvm_dir,
            libcxx_dir,
            gcc_dir,
            libstdcxx_dir,
            resource_dir,
            kiln_builtin_22,
            kiln_builtin,
            sys_dir,
            toolchain_json,
            fake_cargo,
        }
    }

    fn default_search_json(&self) -> String {
        fake_search_json(
            &[self.libstdcxx_dir.as_path()],
            &[self.libcxx_dir.as_path()],
            &[self.kiln_builtin_22.as_path(), self.kiln_builtin.as_path()],
            &[self.sys_dir.as_path()],
        )
    }

    fn write_toolchain_json(&self, json: &str) {
        std::fs::write(&self.toolchain_json, json).unwrap();
    }

    fn step_env(&self) -> ci::StepEnv {
        let mut env = ci::StepEnv::isolated(Some(self.bin_dir.as_os_str().to_os_string()));
        env.test_root = Some(self.f.root().to_path_buf());
        env
    }
}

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
    };
    let mut out2 = Vec::new();
    let ok2 =
        ci::run(&opts_req, env.f.root(), fake_cargo.as_os_str(), &fake_xtask, &step_env, &mut out2);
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
    let cargo = write_cargo_script(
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
        let mut vars = vec![
            (OsString::from("PATH"), std::env::var_os("PATH").unwrap_or_default()),
            (OsString::from("SLIP_TEST_ROOT"), env_xf.f.root().as_os_str().to_os_string()),
            (OsString::from("CARGO_TARGET_DIR"), env_xf.target_dir.as_os_str().to_os_string()),
            (OsString::from("CARGO_HOME"), env_xf.cargo_home.as_os_str().to_os_string()),
        ];
        if let Some(v) = caller {
            vars.push((OsString::from(ci::REQUIRE_ALL), OsString::from(v)));
        }
        let step_env = ci::StepEnv::from_vars(vars, None, 4);
        let opts = Options {
            steps: vec!["transform", "clang-lint"],
            keep_going: false,
            require_no_skips: Vec::new(),
            shard: None,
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
        "test --doc",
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
        let mut vars = vec![
            (OsString::from("PATH"), std::env::var_os("PATH").unwrap_or_default()),
            (OsString::from("SLIP_TEST_ROOT"), env.f.root().as_os_str().to_os_string()),
            (OsString::from("CARGO_TARGET_DIR"), env.target_dir.as_os_str().to_os_string()),
            (OsString::from("CARGO_HOME"), env.cargo_home.as_os_str().to_os_string()),
        ];
        for (k, v) in *caller {
            vars.push((OsString::from(k), OsString::from(v)));
        }
        let step_env = ci::StepEnv::from_vars(vars, None, 4);
        let opts = Options {
            steps: vec!["transform", "clang-lint"],
            keep_going: false,
            require_no_skips: Vec::new(),
            shard: None,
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
            "metadata --no-deps",
            "test --doc",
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
        let mut vars = vec![
            (OsString::from("PATH"), std::env::var_os("PATH").unwrap_or_default()),
            (OsString::from("SLIP_TEST_ROOT"), env.f.root().as_os_str().to_os_string()),
            (OsString::from("CARGO_TARGET_DIR"), env.target_dir.as_os_str().to_os_string()),
            (OsString::from("CARGO_HOME"), env.cargo_home.as_os_str().to_os_string()),
        ];
        for (k, v) in caller {
            vars.push((OsString::from(k), OsString::from(v)));
        }
        let step_env = ci::StepEnv::from_vars(vars, None, 4);
        let opts = Options {
            steps: vec!["transform", "clang-lint"],
            keep_going: false,
            require_no_skips: Vec::new(),
            shard: None,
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
             if [ \"$1\" = test ] && [ \"$2\" = --no-run ]; then\n\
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

    // Every expected child process dumped its environment.
    let expected_dumps = [
        "probe-rustc-ver.env",
        "probe-rustc-vV.env",
        "probe-clangc-ver.env",
        "probe-slip-toolchain.env",
        "cargo-fmt---all.env",
        "cargo-clippy---all-targets.env",
        "cargo-test---no-run.env",
        "cargo-metadata---no-deps.env",
        "cargo-test---doc.env",
        "cargo-clippy--p-kiln.env",
        "cargo-test---no-run-kiln.env",
        "cargo-test---doc-kiln.env",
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
        let is_doc_test = file.contains("---doc");

        for k in seen.keys() {
            let ks = k.to_string_lossy();
            let gate_set = (is_test_bin && (ks == "SLIP_REQUIRE_ALL" || ks == "OUT_DIR"))
                || (is_doc_test && ks == "SLIP_REQUIRE_ALL");
            assert!(
                ci::is_gate_env_var(k) || gate_set,
                "{file}: unlisted variable `{ks}` leaked into child environment! seen={seen:?}"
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
    // canary & compiles go through `oracles::clang_command` (ONLY `TMPDIR`), while
    // `clang-lint`'s `--version` query receives `gate_env`.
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
        if argv.as_slice() == ["--version"] {
            clangpp_version_runs += 1;
            for k in seen.keys() {
                assert!(ci::is_gate_env_var(k), "clangpp --version leaked {k:?}");
            }
            for &(unlisted_k, _) in unlisted {
                assert!(!seen.contains_key(std::ffi::OsStr::new(unlisted_k)));
            }
        } else {
            clangpp_oracle_runs += 1;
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
    let vars = vec![
        (OsString::from("PATH"), std::env::var_os("PATH").unwrap_or_default()),
        (OsString::from("SLIP_TEST_ROOT"), env.f.root().as_os_str().to_os_string()),
        (OsString::from("CARGO_TARGET_DIR"), env.target_dir.as_os_str().to_os_string()),
        (OsString::from("CARGO_HOME"), env.cargo_home.as_os_str().to_os_string()),
        (OsString::from("CARGO_MANIFEST_DIR"), OsString::from("/wrong/caller/manifest")),
        (OsString::from("ZZ_UNLISTED"), OsString::from("nope")),
    ];
    let step_env = ci::StepEnv::from_vars(vars, None, 4);
    let opts = Options {
        steps: vec!["transform", "clang-lint"],
        keep_going: false,
        require_no_skips: Vec::new(),
        shard: None,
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
                 if [ \"$1\" = test ] && [ \"$2\" = --no-run ]; then\n\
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
        for want in ["clippy --all-targets", "test --no-run", "test --doc", "check --workspace"] {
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
                 if [ \"$1\" = test ] && [ \"$2\" = --no-run ]; then cat '{test}'; exit 0; fi\n\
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
             if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
             if [ \"$1\" = test ] && [ \"$2\" = --no-run ]; then cat '{test}'; exit 0; fi\n\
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
             if [ \"$1\" = test ] && [ \"$2\" = --no-run ]; then cat '{test}'; exit 0; fi\n\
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

/// Builds a real-host `StepEnv` from the current process (preserving `CARGO`,
/// `CARGO_HOME`, `CARGO_TARGET_DIR`, `RUSTUP_HOME`, `CARGO_TARGET_*_RUNNER`,
/// `PATH`, etc. so tests pass both plain and under `scripts/env.sh`) with
/// `SLIP_BLESS` and `SLIP_CI_REQUIRE_NO_SKIPS` cleared.
fn real_host_step_env() -> ci::StepEnv {
    let mut env = ci::StepEnv::from_process();
    env.bless = None;
    env.require_no_skips.clear();
    env.probe_runner = Some(PathBuf::from(env!("CARGO_BIN_EXE_xtask")));
    env
}

/// Builds a fake LLVM `<major>` prefix inside `f` matching the exact shape of
/// `origin/review-probes/246c:xtask/tests/zz_review-246c-libcxx.sh` (`bin/{opt,
/// llc,clang++,llvm-config}`, `lib/clang/<major>`, `include/c++/v1/ranges`).
fn make_fake_llvm_prefix(f: &Fixture, rel: &str, major: u32, version: &str) -> PathBuf {
    let prefix = f.path(rel);
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    std::fs::create_dir_all(prefix.join(format!("lib/clang/{major}"))).unwrap();
    std::fs::create_dir_all(prefix.join("include/c++/v1")).unwrap();
    std::fs::write(prefix.join("include/c++/v1/ranges"), format!("// fake ranges {major}\n"))
        .unwrap();
    let prefix = prefix.canonicalize().unwrap();
    for tool in ["opt", "llc", "clang++"] {
        let _ = write_script(f, &format!("{rel}/bin/{tool}"), "exit 0\n");
    }
    let _ = write_script(
        f,
        &format!("{rel}/bin/llvm-config"),
        &format!(
            "case \"$1\" in --version) echo {version};; --prefix) echo '{}';; *) exit 0;; esac\n",
            prefix.display()
        ),
    );
    prefix
}

/// Flipped WP-246 FR3 H4 pin (`docs/wp/WP-257.md`, kills M1 & M2):
/// with a fake LLVM 22 prefix (matching `zz_review-246c-libcxx.sh`) first on
/// `PATH`, `ci::run --step preflight` queries the real `slip toolchain --json`,
/// records Kiln's LLVM 22 selection on the `host:` line, and FAILS preflight
/// naming BOTH Kiln's LLVM 22 selection and the `clang++-19` oracle's LLVM 19
/// selection (and both libc++ include bases).
#[test]
fn wp246_residue_host_libcxx_is_probed() {
    let f = Fixture::empty("wp257-fake-llvm22");
    let fake_llvm22 = make_fake_llvm_prefix(&f, "llvm-22", 22, "22.1.0");
    let fake_libcxx = fake_llvm22.join("include/c++/v1");

    let mut step_env = real_host_step_env();
    let sys_path = std::env::var_os("PATH").unwrap_or_default();
    let combined_path = std::env::join_paths(
        std::iter::once(fake_llvm22.join("bin")).chain(std::env::split_paths(&sys_path)),
    )
    .unwrap();
    step_env.set_gate_var("PATH", combined_path);

    let cargo = step_env.cargo();
    let opts = Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(
        &opts,
        repo_root(),
        &cargo,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        &step_env,
        &mut out,
    );
    let text = String::from_utf8(out).unwrap();
    assert!(!ok, "fake LLVM 22 prefix on PATH MUST fail preflight:\n{text}");
    assert!(text.contains("preflight: FAILED\n"), "{text}");
    assert!(text.contains("ci: FAILED (preflight)\n"), "{text}");

    // `host:` line records Kiln's actual LLVM 22 selection, NOT a fixed `/usr/lib/llvm-19` path.
    let first = text.lines().next().unwrap_or("");
    let parsed: BTreeMap<String, String> =
        ci::parse_host_line(first).expect("parse host line").into_iter().collect();
    assert_eq!(
        parsed.get("kiln.llvm_dir").map(String::as_str),
        Some(fake_llvm22.to_str().unwrap()),
        "{first}"
    );
    assert_eq!(parsed.get("kiln.llvm_major").map(String::as_str), Some("22"), "{first}");
    assert_eq!(
        parsed.get("kiln.libcxx").map(String::as_str),
        Some(fake_libcxx.to_str().unwrap()),
        "{first}"
    );
    assert_eq!(
        parsed.get("kiln.clangxx").map(String::as_str),
        Some(fake_llvm22.join("bin/clang++").to_str().unwrap()),
        "{first}"
    );

    // Failure names BOTH Kiln's LLVM 22 selection AND the clang++-19 oracle's
    // LLVM 19 selection, and tells the user what to do (N-4).
    assert!(
        text.contains("LLVM 22")
            && text.contains(&fake_llvm22.display().to_string())
            && text.contains("LLVM 19")
            && text.contains("clang++-19")
            && text.contains("put LLVM 19's bin directory first on PATH"),
        "preflight must name both LLVM selections and remediation:\n{text}"
    );
    assert!(
        text.contains(&fake_libcxx.display().to_string()),
        "preflight must name Kiln's libc++ include base:\n{text}"
    );

    // Pure major-only variant (kills M2 even when libc++ include base and
    // identity match): FakeHost where search lists, identity, and gcc match
    // the oracle, ONLY `llvm_major` is 22 instead of 19 -> MUST STILL FAIL!
    let host_m2 = FakeHost::complete("wp257-major-only-mismatch");
    let fake_llvm22_dir = host_m2.f.path("fake_llvm_22");
    std::fs::create_dir_all(&fake_llvm22_dir).unwrap();
    let fake_llvm22_dir = fake_llvm22_dir.canonicalize().unwrap();
    host_m2.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":22,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
        json_escape(&fake_llvm22_dir.to_string_lossy()),
        json_escape(&host_m2.clangxx_path.to_string_lossy()),
        json_escape(&host_m2.libcxx_dir.to_string_lossy()),
        json_escape(&host_m2.libcxx_dir.to_string_lossy()),
        json_escape(&host_m2.gcc_dir.to_string_lossy()),
        json_escape(&host_m2.libstdcxx_dir.to_string_lossy()),
        json_escape(&host_m2.resource_dir.to_string_lossy()),
        host_m2.default_search_json(),
    ));
    let env_m2 = host_m2.step_env();
    let info_m2 =
        ci::probe_host_with_cargo(host_m2.f.root(), host_m2.fake_cargo.as_os_str(), &env_m2);
    let failures_m2 = ci::check_preflight(&info_m2, &env_m2);
    assert!(
        failures_m2.iter().any(|m| {
            m.contains("LLVM 22")
                && m.contains(&fake_llvm22_dir.display().to_string())
                && m.contains("LLVM 19")
        }),
        "major-only mismatch must fail preflight naming both LLVM selections: {failures_m2:?}"
    );
}

/// WP-257: with no fake prefix, `ci::run --step preflight` passes and every
/// `kiln.*` field parsed from the `host:` line equals what `slip toolchain --json`
/// prints verbatim in the same gate environment.
#[test]
fn wp257_host_line_matches_slip_toolchain_verbatim() {
    let step_env = real_host_step_env();
    let cargo = step_env.cargo();
    let opts = Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(
        &opts,
        repo_root(),
        &cargo,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        &step_env,
        &mut out,
    );
    let text = String::from_utf8(out).unwrap();
    assert!(ok, "clean host preflight must pass:\n{text}");
    assert!(text.contains("preflight: ok ("), "{text}");
    assert!(text.contains("ci: ok\n"), "{text}");

    let first = text.lines().next().unwrap_or("");
    let parsed: BTreeMap<String, String> =
        ci::parse_host_line(first).expect("parse host line").into_iter().collect();

    // Run `slip toolchain --json` directly in the same gate env and compare verbatim.
    let direct_out = test_runner::command_with_env(&cargo, &step_env.gate_env)
        .args([
            "run",
            "--quiet",
            "--package",
            "slip_cli",
            "--bin",
            "slip",
            "--",
            "toolchain",
            "--json",
        ])
        .current_dir(repo_root())
        .output()
        .expect("run slip toolchain --json");
    assert!(direct_out.status.success(), "{direct_out:?}");
    let tc = ci::parse_kiln_toolchain_json(&direct_out.stdout).expect("parse direct JSON");

    assert_eq!(parsed.get("kiln").map(String::as_str), Some(tc.kiln_pin.as_str()));
    let expected_compat = tc.clang_compat.to_string();
    assert_eq!(parsed.get("kiln.clang_compat").map(String::as_str), Some(expected_compat.as_str()));
    assert_eq!(
        parsed.get("kiln.llvm_dir").map(String::as_str),
        Some(tc.llvm_dir.as_deref().and_then(Path::to_str).unwrap_or("none"))
    );
    let expected_major = tc.llvm_major.map_or_else(|| "none".to_owned(), |m| m.to_string());
    assert_eq!(parsed.get("kiln.llvm_major").map(String::as_str), Some(expected_major.as_str()));
    assert_eq!(
        parsed.get("kiln.libcxx").map(String::as_str),
        Some(tc.libcxx_include_base.as_deref().and_then(Path::to_str).unwrap_or("none"))
    );
    assert_eq!(
        parsed.get("kiln.gcc").map(String::as_str),
        Some(tc.gcc.as_ref().and_then(|g| g.path.to_str()).unwrap_or("none"))
    );
    assert_eq!(parsed.get("kiln.resource_dir").map(String::as_str), tc.resource_dir.to_str());
    assert_eq!(
        parsed.get("kiln.clangxx").map(String::as_str),
        Some(tc.clangxx.as_deref().and_then(Path::to_str).unwrap_or("none"))
    );
    assert!(
        tc.llvm_dir.is_some() && tc.llvm_major == Some(19) && tc.clangxx.is_some(),
        "real host must select LLVM 19 with clang++: {tc:?}"
    );
}

/// WP-257 variant (same major 19, DIFFERENT libc++ include base; kills M3):
/// a fake LLVM 19 prefix first on `PATH` with its own `include/c++/v1` gives
/// `llvm_major = 19` (matching `clang++-19`), yet preflight MUST STILL FAIL
/// because Kiln's `-stdlib=libc++` search list differs from `clang++-19`'s
/// (and identity also fires unless `bin/clang++` links to the real driver).
#[test]
fn wp257_fake_llvm19_different_libcxx_base_fails_preflight() {
    let f = Fixture::empty("wp257-fake-llvm19-libcxx");
    let fake_llvm19 = make_fake_llvm_prefix(&f, "llvm-19-alt", 19, "19.1.7");
    let fake_libcxx = fake_llvm19.join("include/c++/v1");

    let mut step_env = real_host_step_env();
    let sys_path = std::env::var_os("PATH").unwrap_or_default();
    let combined_path = std::env::join_paths(
        std::iter::once(fake_llvm19.join("bin")).chain(std::env::split_paths(&sys_path)),
    )
    .unwrap();
    step_env.set_gate_var("PATH", combined_path);

    let cargo = step_env.cargo();
    let opts = Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(
        &opts,
        repo_root(),
        &cargo,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        &step_env,
        &mut out,
    );
    let text = String::from_utf8(out).unwrap();
    assert!(!ok, "different libc++ include base under major 19 MUST fail preflight:\n{text}");
    assert!(text.contains("preflight: FAILED\n"), "{text}");

    let first = text.lines().next().unwrap_or("");
    let parsed: BTreeMap<String, String> =
        ci::parse_host_line(first).expect("parse host line").into_iter().collect();
    assert_eq!(parsed.get("kiln.llvm_major").map(String::as_str), Some("19"), "{first}");
    assert_eq!(
        parsed.get("kiln.libcxx").map(String::as_str),
        Some(fake_libcxx.to_str().unwrap()),
        "{first}"
    );
    assert_eq!(
        parsed.get("kiln.clangxx").map(String::as_str),
        Some(fake_llvm19.join("bin/clang++").to_str().unwrap()),
        "{first}"
    );

    // Must NOT complain about LLVM major mismatch (both are 19), MUST report
    // both the identity mismatch and the `-stdlib=libc++` search-list mismatch.
    assert!(!text.contains("selected LLVM 19") || !text.contains("expected 19"), "{text}");
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM")
            && text.contains("Kiln -stdlib=libc++ search list")
            && text.contains(&fake_libcxx.display().to_string())
            && text.contains("/include/c++/v1"),
        "preflight must report identity and -stdlib=libc++ search list mismatch:\n{text}"
    );
}

/// WP-257 variant (`KILN_RESOURCE_DIR`):
/// - When exported in the caller's environment, `StepEnv::from_vars` strips it
///   (noting it in `ci: note:`), so it does NOT alter `kiln.resource_dir` on
///   the `host:` line.
/// - When passed directly to `slip toolchain --json`, a valid resource dir IS
///   reflected verbatim in `resource_dir`, while an empty dir fails closed.
#[test]
fn wp257_kiln_resource_dir_stripped_in_gate_but_reflected_directly() {
    let f = Fixture::empty("wp257-res-dir");
    let real_tc = ci::parse_kiln_toolchain_json(host_slip_toolchain_json().as_bytes())
        .expect("host toolchain json");
    let custom_res = f.path("custom-kiln-res");
    std::fs::create_dir_all(&custom_res).unwrap();
    for entry in std::fs::read_dir(&real_tc.resource_dir).unwrap() {
        let entry = entry.unwrap();
        std::os::unix::fs::symlink(entry.path(), custom_res.join(entry.file_name())).unwrap();
    }
    let custom_res = custom_res.canonicalize().unwrap();

    // 1. Caller exports `KILN_RESOURCE_DIR` -> gate strips it & notes it.
    let mut caller_vars: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(k, _)| {
            k != std::ffi::OsStr::new("SLIP_BLESS")
                && k != std::ffi::OsStr::new("SLIP_CI_REQUIRE_NO_SKIPS")
                && k != std::ffi::OsStr::new("KILN_RESOURCE_DIR")
        })
        .collect();
    caller_vars.push((OsString::from("KILN_RESOURCE_DIR"), custom_res.as_os_str().to_os_string()));
    let gate_env = ci::StepEnv::from_vars(caller_vars, None, 4);
    assert!(
        gate_env.dropped_slip_kiln_vars.contains(&"KILN_RESOURCE_DIR".to_owned()),
        "KILN_RESOURCE_DIR must be dropped: {:?}",
        gate_env.dropped_slip_kiln_vars
    );

    let cargo = gate_env.cargo();
    let opts = Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(
        &opts,
        repo_root(),
        &cargo,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        &gate_env,
        &mut out,
    );
    let text = String::from_utf8(out).unwrap();
    assert!(ok, "gate preflight with caller KILN_RESOURCE_DIR must still pass:\n{text}");
    assert!(
        text.contains("ci: note: not in the gate environment:")
            && text.contains("KILN_RESOURCE_DIR"),
        "{text}"
    );
    let first = text.lines().next().unwrap_or("");
    let parsed: BTreeMap<String, String> =
        ci::parse_host_line(first).expect("parse host line").into_iter().collect();
    assert_ne!(
        parsed.get("kiln.resource_dir").map(String::as_str),
        Some(custom_res.to_str().unwrap()),
        "caller KILN_RESOURCE_DIR must not leak into gate's kiln.resource_dir: {first}"
    );

    // 2. Passed directly to `slip toolchain --json` -> reflected verbatim.
    let direct = test_runner::command_with_env(&cargo, &gate_env.gate_env)
        .env("KILN_RESOURCE_DIR", &custom_res)
        .args([
            "run",
            "--quiet",
            "--package",
            "slip_cli",
            "--bin",
            "slip",
            "--",
            "toolchain",
            "--json",
        ])
        .current_dir(repo_root())
        .output()
        .expect("run slip toolchain --json with KILN_RESOURCE_DIR");
    assert!(direct.status.success(), "{direct:?}");
    let tc = ci::parse_kiln_toolchain_json(&direct.stdout).expect("parse JSON");
    assert_eq!(tc.resource_dir, custom_res);
}

/// WP-257 variant (GCC / libstdc++):
/// - `KILN_DEFAULT_GCC` exported in caller env is stripped by gate env and noted.
/// - Missing `gcc`, empty `libstdcxx_include_dirs`, or GCC mismatch between
///   Kiln and `clang++-19` all fail preflight (never silent `ok`).
#[test]
fn wp257_gcc_and_libstdcxx_variants() {
    // 1. Caller-exported `KILN_DEFAULT_GCC` is stripped and noted.
    let env_gcc = ci::StepEnv::from_vars(
        [(OsString::from("KILN_DEFAULT_GCC"), OsString::from("/opt/gcc-16/bin/g++"))],
        None,
        4,
    );
    assert!(env_gcc.dropped_slip_kiln_vars.contains(&"KILN_DEFAULT_GCC".to_owned()));

    // 2. GCC present, but `libstdcxx_include_dirs` is empty -> preflight fails.
    let host_empty_stdcxx = FakeHost::complete("wp257-empty-libstdcxx");
    host_empty_stdcxx.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":[],"resource_dir":"{}","search":{}}}"#,
        json_escape(&host_empty_stdcxx.llvm_dir.to_string_lossy()),
        json_escape(&host_empty_stdcxx.clangxx_path.to_string_lossy()),
        json_escape(&host_empty_stdcxx.libcxx_dir.to_string_lossy()),
        json_escape(&host_empty_stdcxx.libcxx_dir.to_string_lossy()),
        json_escape(&host_empty_stdcxx.gcc_dir.to_string_lossy()),
        json_escape(&host_empty_stdcxx.resource_dir.to_string_lossy()),
        host_empty_stdcxx.default_search_json(),
    ));
    let env1 = host_empty_stdcxx.step_env();
    let info1 = ci::probe_host_with_cargo(
        host_empty_stdcxx.f.root(),
        host_empty_stdcxx.fake_cargo.as_os_str(),
        &env1,
    );
    let f1 = ci::check_preflight(&info1, &env1);
    assert!(
        f1.iter().any(|m| m.contains("no libstdc++")),
        "empty libstdcxx_include_dirs must fail preflight: {f1:?}"
    );

    // 3. Kiln selects a DIFFERENT GCC installation than `clang++-19` -> preflight fails naming both.
    let host_mismatch = FakeHost::complete("wp257-gcc-mismatch");
    let other_gcc = host_mismatch.f.path("fake_gcc/aarch64-linux-gnu/13");
    std::fs::create_dir_all(&other_gcc).unwrap();
    let other_gcc = other_gcc.canonicalize().unwrap();
    host_mismatch.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"13"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
        json_escape(&host_mismatch.llvm_dir.to_string_lossy()),
        json_escape(&host_mismatch.clangxx_path.to_string_lossy()),
        json_escape(&host_mismatch.libcxx_dir.to_string_lossy()),
        json_escape(&host_mismatch.libcxx_dir.to_string_lossy()),
        json_escape(&other_gcc.to_string_lossy()),
        json_escape(&host_mismatch.libstdcxx_dir.to_string_lossy()),
        json_escape(&host_mismatch.resource_dir.to_string_lossy()),
        host_mismatch.default_search_json(),
    ));
    let env2 = host_mismatch.step_env();
    let info2 = ci::probe_host_with_cargo(
        host_mismatch.f.root(),
        host_mismatch.fake_cargo.as_os_str(),
        &env2,
    );
    let f2 = ci::check_preflight(&info2, &env2);
    assert!(
        f2.iter().any(|m| {
            m.contains("Kiln GCC installation")
                && m.contains(&other_gcc.display().to_string())
                && m.contains(&host_mismatch.gcc_dir.display().to_string())
        }),
        "GCC installation mismatch must fail preflight naming both: {f2:?}"
    );
}

/// WP-257 fail-closed test (kills M4): `slip toolchain --json` non-zero exit,
/// invalid JSON, non-object JSON, missing required fields, inconsistent
/// `llvm_dir`/`llvm_major` or `libcxx_include_base`/`libcxx_include_dirs`,
/// empty `resource_dir`, or `NotQueried` all fail preflight closed.
#[test]
fn wp257_slip_toolchain_failures_fail_closed() {
    // 1. Direct JSON parser rejects every malformed shape.
    for (tag, bad_json) in [
        ("empty", ""),
        ("invalid-json", "{bad"),
        ("array", "[]"),
        (
            "missing-kiln-pin",
            r#"{"target":"x86_64-unknown-linux-gnu","clang_compat":22,"llvm_dir":null,"llvm_major":null,"clangxx":null,"libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
        (
            "bad-kiln-pin",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"nothex!","clang_compat":22,"llvm_dir":null,"llvm_major":null,"clangxx":null,"libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
        (
            "zero-clang-compat",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":0,"llvm_dir":null,"llvm_major":null,"clangxx":null,"libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
        (
            "missing-clangxx",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":null,"llvm_major":null,"libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
        (
            "missing-libcxx",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":"/usr/lib/llvm-19","llvm_major":19,"clangxx":"/usr/lib/llvm-19/bin/clang++","libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
        (
            "libcxx-base-without-dirs",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":null,"llvm_major":null,"clangxx":null,"libcxx_include_base":"/usr/include/c++/v1","libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
        (
            "missing-search",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":null,"llvm_major":null,"clangxx":null,"libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res"}"#,
        ),
        (
            "missing-resource-dir",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":"/usr/lib/llvm-19","llvm_major":19,"clangxx":"/usr/lib/llvm-19/bin/clang++","libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"search":[]}"#,
        ),
        (
            "empty-resource-dir",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":"/usr/lib/llvm-19","llvm_major":19,"clangxx":"/usr/lib/llvm-19/bin/clang++","libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"","search":[]}"#,
        ),
        (
            "dir-without-major",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":"/usr/lib/llvm-19","llvm_major":null,"clangxx":"/usr/lib/llvm-19/bin/clang++","libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
        (
            "major-without-dir",
            r#"{"target":"x86_64-unknown-linux-gnu","kiln_pin":"012345678","clang_compat":22,"llvm_dir":null,"llvm_major":19,"clangxx":null,"libcxx_include_base":null,"libcxx_include_dirs":[],"gcc":null,"libstdcxx_include_dirs":[],"resource_dir":"/res","search":[]}"#,
        ),
    ] {
        assert!(
            ci::parse_kiln_toolchain_json(bad_json.as_bytes()).is_err(),
            "{tag}: malformed JSON must fail closed"
        );
    }

    // 2, 3, 5, 6. Non-zero `slip toolchain`, malformed JSON, non-zero
    //             `cargo build -p slip_cli`, and missing `slip` bin artifact
    //             all fail preflight closed.
    let opts = Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
    for (tag, extra_cfg, expect) in [
        ("exit1", "slip_toolchain_exit=1", "failed to query Kiln toolchain"),
        ("badjson", "slip_toolchain_stdout=not json at all\\n", "malformed toolchain JSON"),
        ("build-exit1", "slip_build_exit=1", "failed to query Kiln toolchain"),
        (
            "no-slip-bin",
            r#"slip_build_stdout={"reason":"build-finished","success":true}\n"#,
            "reported no `slip` executable",
        ),
    ] {
        let host = FakeHost::complete(&format!("wp257-tc-{tag}"));
        let cargo = write_fake_cargo(
            &host.f,
            &format!("bad_cargo_{tag}"),
            &format!("real_xtask={}\n{extra_cfg}\n", env!("CARGO_BIN_EXE_xtask")),
        );
        let env = host.step_env();
        let mut out = Vec::new();
        let ok = ci::run(
            &opts,
            host.f.root(),
            cargo.as_os_str(),
            Path::new("/nonexistent/xtask"),
            &env,
            &mut out,
        );
        let text = String::from_utf8(out).unwrap();
        assert!(!ok, "{tag}: must fail preflight closed:\n{text}");
        assert!(text.contains(expect), "{tag}: expected `{expect}` in:\n{text}");
        assert!(text.contains("kiln.llvm_dir=missing"), "{tag}: {text}");
    }

    // 4. `NotQueried` passed directly to `check_preflight` fails closed.
    let host_nq = FakeHost::complete("wp257-tc-notqueried");
    let env_nq = host_nq.step_env();
    let info_not_queried = ci::probe_host(host_nq.f.root(), &env_nq);
    let failures_nq = ci::check_preflight(&info_not_queried, &env_nq);
    assert!(
        failures_nq.iter().any(|m| m.contains("was not queried")),
        "NotQueried must fail preflight closed: {failures_nq:?}"
    );
}

fn gate_lookup_var(env: &ci::StepEnv, name: &str) -> Option<OsString> {
    env.gate_env.iter().rev().find(|(k, _)| k == std::ffi::OsStr::new(name)).map(|(_, v)| v.clone())
}

fn find_on_path_var(path: &std::ffi::OsStr, name: &str) -> PathBuf {
    std::env::split_paths(path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("{name} not on PATH"))
}

fn prepend_gate_path(env: &mut ci::StepEnv, dir: &Path) {
    let sys = gate_lookup_var(env, "PATH").unwrap_or_default();
    let joined =
        std::env::join_paths(std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&sys)))
            .unwrap();
    env.set_gate_var("PATH", joined);
}

fn run_real_preflight(env: &ci::StepEnv) -> (bool, String) {
    let cargo = env.cargo();
    let opts = Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    let ok =
        ci::run(&opts, repo_root(), &cargo, Path::new(env!("CARGO_BIN_EXE_xtask")), env, &mut out);
    (ok, String::from_utf8(out).unwrap())
}

/// WP-257 FR1 V-1 (probe R1, kills MR1): the `transform` / `clang-lint` oracle
/// runs `clang++-19` with no `-stdlib=` flag, so it uses clang's default C++
/// library; Kiln's default is libstdc++. A `clang++-19` wrapper that injects
/// `-stdlib=libc++` MUST fail preflight with BOTH the identity message AND the
/// default search-list difference naming both C++ include directory lists.
#[test]
fn wp257_oracle_default_stdlib_differs_from_kiln_fails_preflight() {
    let f = Fixture::empty("wp257-v1-default-stdlib");
    let mut env = real_host_step_env();
    let real = host_kiln_clangxx();
    let _ = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -stdlib=libc++ \"$@\"\n", real.display()),
    );
    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_real_preflight(&env);
    assert!(
        !ok,
        "oracle clang++-19 defaulting to libc++ while Kiln defaults to libstdc++ MUST fail:\n{text}"
    );
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM")
            && text.contains("Kiln default search list")
            && text.contains("differs from clang oracle")
            && text.contains("/include/c++/v1")
            && text.contains("/include/c++/"),
        "preflight must report identity and both default search lists:\n{text}"
    );
}

/// WP-257 FR1 V-2 (probe R2, kills M8): when Kiln selects a GCC installation
/// and the `clang++-19` oracle reports none (`--gcc-toolchain=<empty dir>`),
/// preflight MUST fail closed with BOTH the identity message AND the GCC
/// mismatch message naming both sides.
#[test]
fn wp257_oracle_without_gcc_fails_preflight() {
    let f = Fixture::empty("wp257-v2-no-gcc");
    let nogcc = f.path("nogcc");
    std::fs::create_dir_all(&nogcc).unwrap();
    let mut env = real_host_step_env();
    let real = host_kiln_clangxx();
    let _ = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' --gcc-toolchain='{}' \"$@\"\n", real.display(), nogcc.display()),
    );
    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_real_preflight(&env);
    assert!(
        !ok,
        "Kiln having a GCC installation while oracle reports none MUST fail preflight:\n{text}"
    );
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM")
            && text.contains("Kiln selected GCC installation")
            && text.contains("reported no GCC installation"),
        "preflight must report identity and GCC mismatch:\n{text}"
    );
}

/// WP-257 FR1 MF-1 (probe R3, kills M9): `slip toolchain --json` MUST run the
/// exact `slip` executable `transform` builds (from `cargo build -p slip_cli
/// --message-format=json-render-diagnostics` via `slip_from_cargo_messages`),
/// spawned directly in `gate_env` with NO `cargo run` and NO target runner.
///
/// 1. With fake LLVM 22 first on `PATH` and `CARGO_TARGET_<triple>_RUNNER`
///    exporting `KILN_LLVM_DIR=<real-llvm-19>`, `host:` MUST still report the
///    LLVM 22 that the directly-spawned `transform` `slip` selects and
///    preflight MUST fail naming both LLVM 22 and LLVM 19.
/// 2. When cargo reports `slip` at a custom artifact path (e.g.
///    `build.target-dir` / `build.target`), `probe_host_with_cargo` runs that
///    exact reported executable directly (not `$CARGO_TARGET_DIR/debug/slip`
///    and never through any configured target runner).
#[test]
fn wp257_host_line_names_what_the_transform_slip_selects() {
    // 1. Real host + fake LLVM 22 on PATH + runner pinning KILN_LLVM_DIR=real LLVM 19.
    let f = Fixture::empty("wp257-mf1-runner");
    let mut env = real_host_step_env();
    let path = gate_lookup_var(&env, "PATH").unwrap();
    let real_clang = std::fs::canonicalize(find_on_path_var(&path, "clang++-19")).unwrap();
    // `/usr/lib/llvm-19/bin/clang` -> `/usr/lib/llvm-19`.
    let real_llvm = real_clang.parent().and_then(Path::parent).unwrap().to_path_buf();

    let prefix = make_fake_llvm_prefix(&f, "llvm-22", 22, "22.1.0");
    prepend_gate_path(&mut env, &prefix.join("bin"));

    let runner = write_script(
        &f,
        "runner.sh",
        &format!("KILN_LLVM_DIR='{}'; export KILN_LLVM_DIR; exec \"$@\"\n", real_llvm.display()),
    );
    let triple = test_runner::target_triple_with_env(&env.gate_env).expect("triple");
    env.set_gate_var(test_runner::runner_env_var(&triple), runner.as_os_str());

    let (ok, text) = run_real_preflight(&env);
    assert!(!ok, "runner pinning KILN_LLVM_DIR=19 must not hide LLVM 22 from preflight:\n{text}");
    assert!(
        text.contains("LLVM 22") && text.contains("LLVM 19"),
        "preflight must report LLVM 22 vs LLVM 19:\n{text}"
    );
    let first = text.lines().next().unwrap_or("");
    let parsed: BTreeMap<String, String> =
        ci::parse_host_line(first).expect("host line").into_iter().collect();

    // Build `slip` with the exact BUILD_SLIP_ARGS `transform` uses and spawn it directly.
    let cargo = env.cargo();
    let built = test_runner::command_with_env(&cargo, &env.gate_env)
        .args(xtask::transform::BUILD_SLIP_ARGS)
        .current_dir(repo_root())
        .output()
        .expect("build slip");
    assert!(built.status.success(), "{built:?}");
    let slip_exe =
        xtask::transform::slip_from_cargo_messages(&String::from_utf8(built.stdout).unwrap())
            .expect("slip artifact");
    let direct = test_runner::command_with_env(&slip_exe, &env.gate_env)
        .args(["toolchain", "--json"])
        .current_dir(repo_root())
        .output()
        .expect("run slip directly");
    assert!(direct.status.success(), "{direct:?}");
    let tc = ci::parse_kiln_toolchain_json(&direct.stdout).expect("json");
    assert_eq!(tc.llvm_dir.as_deref(), Some(prefix.as_path()), "direct slip sees fake LLVM 22");
    assert_eq!(
        parsed.get("kiln.llvm_dir").map(PathBuf::from).as_deref(),
        tc.llvm_dir.as_deref(),
        "host: line must name the LLVM the directly-spawned transform slip selects:\n{text}"
    );
    assert_eq!(parsed.get("kiln.llvm_major").map(String::as_str), Some("22"), "{text}");

    // 2. Custom artifact path reported by Cargo JSON (never derived from target dir)
    //    and a poisoning runner that must NEVER execute.
    let f2 = Fixture::empty("wp257-mf1-custom-artifact");
    let runner_marker = f2.path("runner-must-not-run");
    let poison_runner = write_script(
        &f2,
        "poison-runner.sh",
        &format!("echo ran > '{}'; exit 99\n", runner_marker.display()),
    );
    let custom_slip = write_script(
        &f2,
        "custom-target/nested/slip",
        r#"cat <<'EOF'
{"target":"x86_64-unknown-linux-gnu","kiln_pin":"abcdef012","clang_compat":22,"llvm_dir":"/opt/custom-llvm-19","llvm_major":19,"clangxx":"/opt/custom-llvm-19/bin/clang++","libcxx_include_base":"/opt/custom-llvm-19/include/c++/v1","libcxx_include_dirs":["/opt/custom-llvm-19/include/c++/v1"],"gcc":{"path":"/opt/gcc/14","triple":"x86_64-linux-gnu","version":"14"},"libstdcxx_include_dirs":["/opt/gcc/14/include"],"resource_dir":"/opt/custom-res","search":[]}
EOF
"#,
    );
    let fake_cargo =
        write_fake_cargo(&f2, "cargo", &format!("slip_bin={}\n", custom_slip.display()));
    let mut env2 = real_host_step_env();
    env2.set_gate_var(test_runner::runner_env_var(&triple), poison_runner.as_os_str());
    let info2 = ci::probe_host_with_cargo(f2.root(), fake_cargo.as_os_str(), &env2);
    assert!(
        !runner_marker.exists(),
        "target runner must NEVER execute for `slip toolchain --json`"
    );
    assert_eq!(
        info2.slip_exe.as_deref(),
        Some(custom_slip.as_path()),
        "HostInfo::slip_exe must record the exact executable reported by cargo"
    );
    let line2 = ci::format_host_line(&info2);
    let fields2: BTreeMap<String, String> =
        ci::parse_host_line(&line2).expect("host line").into_iter().collect();
    assert_eq!(fields2.get("kiln").map(String::as_str), Some("abcdef012"), "{line2}");
    assert_eq!(
        fields2.get("kiln.llvm_dir").map(String::as_str),
        Some("/opt/custom-llvm-19"),
        "{line2}"
    );
}

/// WP-257 FR1 SF-1 (probe R5, kills M6): `slip toolchain --json` printing valid
/// JSON on stdout AND exiting non-zero (e.g. exit 3) MUST fail preflight
/// closed, pinning the exit-status check independently of JSON parsing.
#[test]
fn wp257_valid_json_with_nonzero_exit_fails_preflight() {
    let f = Fixture::empty("wp257-sf1-json-nonzero");
    let env = real_host_step_env();
    let cargo = env.cargo();
    let real = test_runner::command_with_env(&cargo, &env.gate_env)
        .args([
            "run",
            "--quiet",
            "--package",
            "slip_cli",
            "--bin",
            "slip",
            "--",
            "toolchain",
            "--json",
        ])
        .current_dir(repo_root())
        .output()
        .expect("run real slip toolchain --json");
    assert!(real.status.success(), "{real:?}");
    let tc_file = f.path("tc.json");
    std::fs::write(&tc_file, &real.stdout).unwrap();
    let fake = write_fake_cargo(
        &f,
        "cargo",
        &format!("slip_toolchain_json={}\nslip_toolchain_exit=3\n", tc_file.display()),
    );
    let info = ci::probe_host_with_cargo(repo_root(), fake.as_os_str(), &env);
    let failures = ci::check_preflight(&info, &env);
    assert!(
        failures.iter().any(|m| m.contains("failed to query Kiln toolchain")),
        "valid JSON with non-zero exit must fail preflight closed: {failures:?} / {info:?}"
    );
}

/// WP-257 FR1 confirmation (probe R4): a versioned `llvm-config-22` symlink
/// alone on `PATH` (Debian/apt.llvm.org naming) fails preflight naming both
/// LLVM selections and remediation guidance.
#[test]
fn wp257_versioned_llvm_config_22_fails_preflight() {
    let f = Fixture::empty("wp257-r4-llvm-config-22");
    let prefix = f.path("llvm-22");
    std::fs::create_dir_all(prefix.join("lib/clang/22")).unwrap();
    std::fs::create_dir_all(prefix.join("include/c++/v1")).unwrap();
    std::fs::write(prefix.join("include/c++/v1/ranges"), "// fake\n").unwrap();
    let prefix = prefix.canonicalize().unwrap();
    for tool in ["opt", "llc", "clang++"] {
        let _ = write_script(&f, &format!("llvm-22/bin/{tool}"), "exit 0\n");
    }
    let _ = write_script(
        &f,
        "llvm-22/bin/llvm-config-22",
        &format!(
            "case \"$1\" in --version) echo 22.1.0;; --prefix) echo '{}';; *) exit 0;; esac\n",
            prefix.display()
        ),
    );
    let shim = f.path("shim");
    std::fs::create_dir_all(&shim).unwrap();
    std::os::unix::fs::symlink(prefix.join("bin/llvm-config-22"), shim.join("llvm-config-22"))
        .unwrap();
    let mut env = real_host_step_env();
    prepend_gate_path(&mut env, &shim);
    let (ok, text) = run_real_preflight(&env);
    assert!(!ok, "{text}");
    assert!(
        text.contains("LLVM 22")
            && text.contains("LLVM 19")
            && text.contains(&prefix.display().to_string())
            && text.contains("put LLVM 19's bin directory first on PATH"),
        "{text}"
    );
}

/// WP-257 FR1 N-2: preflight compares the WHOLE ordered `-stdlib=libc++`
/// directory list (including per-target `<base>/<triple>/c++/v1` dirs holding
/// `__config_site`), not just the last `c++/v1` base directory.
#[test]
fn wp257_per_target_libcxx_dir_mismatch_fails_preflight() {
    let host = FakeHost::complete("wp257-n2-per-target");
    let per_target = host.llvm_dir.join("include/aarch64-unknown-linux-gnu/c++/v1");
    std::fs::create_dir_all(&per_target).unwrap();
    let per_target = per_target.canonicalize().unwrap();
    // Kiln reports `[per_target, base]` in its `-stdlib=libc++` search list
    // while FakeHost's `clang++-19` reports only `[base]` -> same `libcxx_include_base`
    // and identity satisfied, different full list -> FAIL!
    let search_json = fake_search_json(
        &[host.libstdcxx_dir.as_path()],
        &[per_target.as_path(), host.libcxx_dir.as_path()],
        &[host.kiln_builtin_22.as_path(), host.kiln_builtin.as_path()],
        &[host.sys_dir.as_path()],
    );
    host.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}","{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
        json_escape(&host.llvm_dir.to_string_lossy()),
        json_escape(&host.clangxx_path.to_string_lossy()),
        json_escape(&host.libcxx_dir.to_string_lossy()),
        json_escape(&per_target.to_string_lossy()),
        json_escape(&host.libcxx_dir.to_string_lossy()),
        json_escape(&host.gcc_dir.to_string_lossy()),
        json_escape(&host.libstdcxx_dir.to_string_lossy()),
        json_escape(&host.resource_dir.to_string_lossy()),
        search_json,
    ));
    let env = host.step_env();
    let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
    let failures = ci::check_preflight(&info, &env);
    assert!(
        failures.iter().any(|m| {
            m.contains("Kiln -stdlib=libc++ search list")
                && m.contains(&per_target.display().to_string())
                && m.contains(&host.libcxx_dir.display().to_string())
        }),
        "per-target libc++ dir mismatch must fail preflight naming both lists: {failures:?}"
    );
}

/// WP-257 FR1 small items (`kiln=` from built `slip` + N-7 `kiln.clang_compat`):
/// when `slip toolchain --json` runs, `host:` takes `kiln=` and
/// `kiln.clang_compat=` directly from the built `slip`, ignoring both
/// `SLIP_KILN_PIN` and `kiln/.git/HEAD`.
#[test]
fn wp257_kiln_pin_and_clang_compat_come_from_built_slip() {
    let host = FakeHost::complete("wp257-kiln-pin-from-slip");
    // Put a DIFFERENT pin in `kiln/.git/HEAD` and in `SLIP_KILN_PIN`.
    host.f.write("kiln/.git/HEAD", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n");
    let mut env = host.step_env();
    env.set_gate_var("SLIP_KILN_PIN", "bbbbbbbbb");
    let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
    let line = ci::format_host_line(&info);
    let parsed: BTreeMap<String, String> =
        ci::parse_host_line(&line).expect("parse host line").into_iter().collect();
    assert_eq!(parsed.get("kiln").map(String::as_str), Some("7445c40de"), "{line}");
    assert_eq!(parsed.get("kiln.clang_compat").map(String::as_str), Some("22"), "{line}");
}

/// WP-257 FR1 bug-class variant probes across all 3 bug classes:
/// 1. Clang config file (`--config clang++.cfg`) setting `-stdlib=libc++` or `-isystem`.
/// 2. `CLANG_DEFAULT_CXX_STDLIB`-style wrapper defaulting to libc++ ONLY when no
///    `-stdlib=` flag is passed (explicit `-stdlib=libc++` and `-nostdinc++` unchanged).
/// 3. `CPLUS_INCLUDE_PATH`: stripped when exported in caller env (preflight passes),
///    caught fail-closed when injected inside a `clang++-19` wrapper.
/// 4. `[env]` in cargo config (`KILN_LLVM_DIR`, `KILN_DEFAULT_GCC`) caught by
///    `cargo-env` on `--step preflight`.
/// 5. `--sysroot=<empty>` in a `clang++-19` wrapper fails preflight.
#[test]
#[allow(clippy::too_many_lines, reason = "covers all 5 FR1 bug-class variant axes in one matrix")]
fn wp257_bug_class_variant_probes() {
    let real_clang = host_kiln_clangxx();

    // 1a. `--config` file setting `-stdlib=libc++` -> fails preflight (identity + default list).
    {
        let f = Fixture::empty("wp257-var-cfg-libcxx");
        let cfg = f.path("clang++.cfg");
        std::fs::write(&cfg, "-stdlib=libc++\n").unwrap();
        let _ = write_script(
            &f,
            "bin/clang++-19",
            &format!("exec '{}' --config '{}' \"$@\"\n", real_clang.display(), cfg.display()),
        );
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &f.path("bin"));
        let (ok, text) = run_real_preflight(&env);
        assert!(!ok, "--config -stdlib=libc++ must fail preflight:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM")
                && text.contains("Kiln default search list"),
            "{text}"
        );
    }

    // 1b. `--config` file injecting `-isystem <extra>` -> fails closed (identity + list).
    {
        let f = Fixture::empty("wp257-var-cfg-isystem");
        let extra = f.path("extra_inc");
        std::fs::create_dir_all(&extra).unwrap();
        let cfg = f.path("clang++.cfg");
        std::fs::write(&cfg, format!("-isystem {}\n", extra.display())).unwrap();
        let _ = write_script(
            &f,
            "bin/clang++-19",
            &format!("exec '{}' --config '{}' \"$@\"\n", real_clang.display(), cfg.display()),
        );
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &f.path("bin"));
        let (ok, text) = run_real_preflight(&env);
        assert!(!ok, "--config -isystem must fail preflight closed:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM")
                && text.contains("Kiln default search list"),
            "{text}"
        );
    }

    // 2. `CLANG_DEFAULT_CXX_STDLIB=libc++`-style wrapper (only injects `-stdlib=libc++`
    //    when no `-stdlib=` and no `-nostdinc++` is on the command line) -> fails (identity + list).
    {
        let f = Fixture::empty("wp257-var-default-stdlib-only");
        let _ = write_script(
            &f,
            "bin/clang++-19",
            &format!(
                "has_flag=0\n\
                 for a in \"$@\"; do\n\
                   case \"$a\" in -stdlib=*|-nostdinc++) has_flag=1 ;; esac\n\
                 done\n\
                 if [ \"$has_flag\" = 0 ]; then\n\
                   exec '{}' -stdlib=libc++ \"$@\"\n\
                 fi\n\
                 exec '{}' \"$@\"\n",
                real_clang.display(),
                real_clang.display(),
            ),
        );
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &f.path("bin"));
        let (ok, text) = run_real_preflight(&env);
        assert!(!ok, "default-only libc++ override must fail preflight:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM")
                && text.contains("Kiln default search list"),
            "{text}"
        );
    }

    // 3a. `CPLUS_INCLUDE_PATH` in caller env -> stripped by gate env, preflight passes.
    {
        let f = Fixture::empty("wp257-var-cplus-caller");
        let extra = f.path("caller_inc");
        std::fs::create_dir_all(&extra).unwrap();
        let mut caller_vars: Vec<(OsString, OsString)> = std::env::vars_os()
            .filter(|(k, _)| {
                k != std::ffi::OsStr::new("SLIP_BLESS")
                    && k != std::ffi::OsStr::new("SLIP_CI_REQUIRE_NO_SKIPS")
                    && k != std::ffi::OsStr::new("CPLUS_INCLUDE_PATH")
            })
            .collect();
        caller_vars.push((OsString::from("CPLUS_INCLUDE_PATH"), extra.as_os_str().to_os_string()));
        let env = ci::StepEnv::from_vars(caller_vars, None, 4);
        let (ok, text) = run_real_preflight(&env);
        assert!(ok, "caller CPLUS_INCLUDE_PATH must be stripped by gate env:\n{text}");
    }

    // 3b. `CPLUS_INCLUDE_PATH` injected inside wrapper `clang++-19` -> fails closed (identity + list)!
    {
        let f = Fixture::empty("wp257-var-cplus-wrapper");
        let extra = f.path("wrapper_inc");
        std::fs::create_dir_all(&extra).unwrap();
        let _ = write_script(
            &f,
            "bin/clang++-19",
            &format!(
                "CPLUS_INCLUDE_PATH='{}' exec '{}' \"$@\"\n",
                extra.display(),
                real_clang.display()
            ),
        );
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &f.path("bin"));
        let (ok, text) = run_real_preflight(&env);
        assert!(!ok, "wrapper-injected CPLUS_INCLUDE_PATH must fail preflight closed:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM")
                && text.contains("Kiln default search list"),
            "{text}"
        );
    }

    // 4. `[env]` in cargo config (`KILN_LLVM_DIR`, `KILN_DEFAULT_GCC`) on
    //    `--step preflight` -> rejected by `cargo-env` before preflight runs.
    for (var_name, var_val) in
        [("KILN_LLVM_DIR", "/opt/evil-llvm"), ("KILN_DEFAULT_GCC", "/opt/evil-gcc")]
    {
        let f = Fixture::empty(&format!("wp257-var-cargo-env-{var_name}"));
        let cargo_home = f.path("cargo_home");
        std::fs::create_dir_all(&cargo_home).unwrap();
        std::fs::write(
            cargo_home.join("config.toml"),
            format!("[env]\n{var_name} = {{ value = \"{var_val}\", force = true }}\n"),
        )
        .unwrap();
        let mut env = real_host_step_env();
        env.set_gate_var("CARGO_HOME", cargo_home.as_os_str());
        env.cargo_home = Some(cargo_home);
        let (ok, text) = run_real_preflight(&env);
        assert!(!ok, "[env] {var_name} must fail on --step preflight:\n{text}");
        assert!(
            text.contains(&format!("ci: cargo adds {var_name} "))
                && text.contains("ci: FAILED (cargo-env)\n")
                && !text.contains("==> preflight"),
            "{var_name}: expected cargo-env failure before preflight:\n{text}"
        );
    }

    // 5. `--sysroot=<empty>` in wrapper `clang++-19` -> fails preflight (identity + list + GCC).
    {
        let f = Fixture::empty("wp257-var-sysroot");
        let empty_sysroot = f.path("empty_sysroot");
        std::fs::create_dir_all(&empty_sysroot).unwrap();
        let _ = write_script(
            &f,
            "bin/clang++-19",
            &format!(
                "exec '{}' --sysroot='{}' \"$@\"\n",
                real_clang.display(),
                empty_sysroot.display()
            ),
        );
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &f.path("bin"));
        let (ok, text) = run_real_preflight(&env);
        assert!(!ok, "wrapper --sysroot=<empty> must fail preflight:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM")
                && text.contains("Kiln default search list")
                && text.contains("reported no GCC installation"),
            "wrapper --sysroot=<empty> must trip identity, search list, and GCC:\n{text}"
        );
    }
}

/// Builds a fake host (identity satisfied, builtin slot present) whose
/// `clang++-19` prints `default` + `oracle_builtin` + `oracle_sys` for default
/// `-v` and `oracle_lc` + `oracle_builtin` + `oracle_sys` for `-stdlib=libc++`,
/// while Kiln reports `kiln_libstdcxx` + `kiln_builtin` + `kiln_sys` and
/// `kiln_lc` + `kiln_builtin` + `kiln_sys`.
#[allow(clippy::too_many_arguments, reason = "explicit fake-host include list fixture")]
fn wp257_fake_include_list_failures(
    tag: &str,
    default: &[&Path],
    kiln_libstdcxx: &[&Path],
    libcxx_lists: Option<(&[&Path], &[&Path])>,
    sys_lists: Option<(&[&Path], &[&Path])>,
    quote_dirs: &[&Path],
    needle: &str,
) -> Vec<String> {
    let f = Fixture::empty(tag);
    let bin = f.path("bin");
    let llvm = f.path("llvm");
    let libcxx = llvm.join("include/c++/v1");
    let oracle_builtin = llvm.join("lib/clang/19/include");
    let gcc = f.path("gcc/aarch64-linux-gnu/14");
    let res = f.path("res");
    let kiln_builtin = res.join("include");
    let usr_inc = f.path("usr_inc");
    for d in [&bin, &libcxx, &oracle_builtin, &gcc, &kiln_builtin, &usr_inc] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(libcxx.join("ranges"), "//\n").unwrap();
    let llvm = llvm.canonicalize().unwrap();
    let libcxx = libcxx.canonicalize().unwrap();
    let oracle_builtin = oracle_builtin.canonicalize().unwrap();
    let gcc = gcc.canonicalize().unwrap();
    let res = res.canonicalize().unwrap();
    let kiln_builtin = kiln_builtin.canonicalize().unwrap();
    let usr_inc = usr_inc.canonicalize().unwrap();

    let list = |dirs: &[&Path]| {
        let mut s = String::new();
        for d in dirs {
            s.push(' ');
            s.push_str(&d.display().to_string());
            s.push_str("\\n");
        }
        s
    };
    let arr = |dirs: &[&Path]| {
        dirs.iter()
            .map(|d| format!("\"{}\"", json_escape(&d.to_string_lossy())))
            .collect::<Vec<_>>()
            .join(",")
    };
    let one_lc: [&Path; 1] = [libcxx.as_path()];
    let (oracle_lc, kiln_lc) = libcxx_lists.unwrap_or((&one_lc, &one_lc));
    let one_sys: [&Path; 1] = [usr_inc.as_path()];
    let (oracle_sys, kiln_sys) = sys_lists.unwrap_or((&one_sys, &one_sys));
    let kiln_base = kiln_lc.last().unwrap();
    let clangxx = write_script(
        &f,
        "bin/clang++-19",
        &format!(
            "is_lc=0; no_b=0\n\
             for a in \"$@\"; do\n\
               case \"$a\" in -stdlib=libc++) is_lc=1 ;; -nobuiltininc) no_b=1 ;; esac\n\
             done\n\
             printf 'Debian clang version 19.1.7 (fake)\\nSelected GCC installation: {g}\\n#include \"...\" search starts here:\\n{q}#include <...> search starts here:\\n' >&2\n\
             if [ \"$is_lc\" = 1 ]; then printf '{olc}' >&2; else printf '{d}' >&2; fi\n\
             if [ \"$no_b\" = 0 ]; then printf ' {ob}\\n' >&2; fi\n\
             printf '{osys}End of search list.\\n' >&2\n\
             exit 0\n",
            g = gcc.display(),
            q = list(quote_dirs),
            olc = list(oracle_lc),
            d = list(default),
            ob = oracle_builtin.display(),
            osys = list(oracle_sys),
        ),
    )
    .canonicalize()
    .unwrap();
    let search_json =
        fake_search_json(kiln_libstdcxx, kiln_lc, &[kiln_builtin.as_path()], kiln_sys);
    let json = format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{llvm}","llvm_major":19,"clangxx":"{cxx}","libcxx_include_base":"{lc}","libcxx_include_dirs":[{klc}],"gcc":{{"path":"{g}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":[{k}],"resource_dir":"{r}","search":{search}}}"#,
        llvm = json_escape(&llvm.to_string_lossy()),
        cxx = json_escape(&clangxx.to_string_lossy()),
        lc = json_escape(&kiln_base.to_string_lossy()),
        klc = arr(kiln_lc),
        g = json_escape(&gcc.to_string_lossy()),
        k = arr(kiln_libstdcxx),
        r = json_escape(&res.to_string_lossy()),
        search = search_json,
    );
    f.write("tc.json", &json);
    let cargo = write_fake_cargo(
        &f,
        "cargo",
        &format!("slip_toolchain_json={}\n", f.path("tc.json").display()),
    );
    let mut env = ci::StepEnv::isolated(Some(bin.as_os_str().to_os_string()));
    env.test_root = Some(f.root().to_path_buf());
    let info = ci::probe_host_with_cargo(f.root(), cargo.as_os_str(), &env);
    ci::check_preflight(&info, &env).into_iter().filter(|m| m.contains(needle)).collect()
}

/// WP-257 FR2 SF-2 (kills MC): the default C++ include directory list is
/// compared whole and in exact order — swapped order, an extra dir, or a
/// missing dir each fail preflight while the identical ordered list passes.
#[test]
fn wp257_default_cxx_list_is_compared_whole_and_in_order() {
    let base = Fixture::empty("wp257-sf2-default-dirs");
    let a = base.path("c++/14");
    let b = base.path("aarch64-linux-gnu/c++/14");
    let c = base.path("c++/14/backward");
    for d in [&a, &b, &c] {
        std::fs::create_dir_all(d).unwrap();
    }
    let (a, b, c) =
        (a.canonicalize().unwrap(), b.canonicalize().unwrap(), c.canonicalize().unwrap());
    let run = |tag: &str, oracle: &[&Path], kiln: &[&Path]| {
        wp257_fake_include_list_failures(
            tag,
            oracle,
            kiln,
            None,
            None,
            &[],
            "Kiln default search list",
        )
    };
    let same = run("wp257-sf2-same", &[&a, &b, &c], &[&a, &b, &c]);
    assert!(same.is_empty(), "control: same default list must pass: {same:?}");
    let swapped = run("wp257-sf2-order", &[&b, &a, &c], &[&a, &b, &c]);
    assert!(!swapped.is_empty(), "swapped default C++ dir order must fail preflight");
    let extra = run("wp257-sf2-extra", &[&a, &b, &c], &[&a, &b]);
    assert!(!extra.is_empty(), "extra oracle default C++ dir must fail preflight");
    let missing = run("wp257-sf2-missing", &[&a, &b], &[&a, &b, &c]);
    assert!(!missing.is_empty(), "missing oracle default C++ dir must fail preflight");
}

/// WP-257 FR2 SF-2 (kills MD): the `-stdlib=libc++` include directory list is
/// compared in exact order (swapping the per-target dir and base fails).
#[test]
fn wp257_libcxx_list_is_compared_in_order() {
    let f = Fixture::empty("wp257-sf2-lcdirs");
    let pt = f.path("include/aarch64-unknown-linux-gnu/c++/v1");
    let base = f.path("include/c++/v1");
    std::fs::create_dir_all(&pt).unwrap();
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("ranges"), "//\n").unwrap();
    let (pt, base) = (pt.canonicalize().unwrap(), base.canonicalize().unwrap());
    let lstd = f.path("c++/14");
    std::fs::create_dir_all(&lstd).unwrap();
    let lstd = lstd.canonicalize().unwrap();
    let kiln: [&Path; 2] = [&pt, &base];
    let same = wp257_fake_include_list_failures(
        "wp257-sf2-lc-same",
        &[&lstd],
        &[&lstd],
        Some((&kiln, &kiln)),
        None,
        &[],
        "Kiln -stdlib=libc++ search list",
    );
    assert!(same.is_empty(), "control: same libc++ list must pass: {same:?}");
    let swapped: [&Path; 2] = [&base, &pt];
    let got = wp257_fake_include_list_failures(
        "wp257-sf2-lc-order",
        &[&lstd],
        &[&lstd],
        Some((&swapped, &kiln)),
        None,
        &[],
        "Kiln -stdlib=libc++ search list",
    );
    assert!(!got.is_empty(), "swapped libc++ dir order must fail preflight");
}

/// WP-257 FR2 SF-3 (kills ME): a `clang++-19` wrapper adding `-idirafter <dir>`
/// appends a directory to `<...>` AFTER the C++ standard library that Kiln does
/// not search; preflight MUST fail with BOTH the identity message AND the
/// default search-list difference naming the extra directory.
#[test]
fn wp257_oracle_idirafter_fails_preflight() {
    let f = Fixture::empty("wp257-sf3-idirafter");
    let extra = f.path("after");
    std::fs::create_dir_all(&extra).unwrap();
    let extra = extra.canonicalize().unwrap();
    std::fs::write(extra.join("only_in_oracle.h"), "int only_in_oracle;\n").unwrap();
    let mut env = real_host_step_env();
    let real = host_kiln_clangxx();
    let wrapper = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -idirafter '{}' \"$@\"\n", real.display(), extra.display()),
    );
    // Confirm the wrapper actually changes the oracle's verdict.
    f.write("t.cpp", "#include <only_in_oracle.h>\nint main() { return only_in_oracle; }\n");
    let tmp = f.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let ran = xtask::transform::oracles::clang_command(&wrapper, &["t.cpp"], f.root(), &tmp, None)
        .output()
        .unwrap();
    assert!(ran.status.success(), "wrapper oracle accepts the TU: {ran:?}");
    let plain = xtask::transform::oracles::clang_command(&real, &["t.cpp"], f.root(), &tmp, None)
        .output()
        .unwrap();
    assert!(!plain.status.success(), "plain clang rejects it");

    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_real_preflight(&env);
    assert!(!ok, "oracle `-idirafter` directory not in Kiln must fail preflight:\n{text}");
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM")
            && text.contains("Kiln default search list")
            && text.contains(&extra.display().to_string()),
        "preflight must report identity, search list diff, and the extra dir:\n{text}"
    );
}

/// WP-257 FR2 SF-3 (kills MF): a `clang++-19` wrapper adding `-iquote <dir>`
/// populates `#include "..."` search directories that Kiln does not search;
/// preflight MUST fail with BOTH the identity message AND the quote-directory
/// message naming the directory.
#[test]
fn wp257_oracle_iquote_fails_preflight() {
    let f = Fixture::empty("wp257-sf3-iquote");
    let extra = f.path("quote");
    std::fs::create_dir_all(&extra).unwrap();
    let extra = extra.canonicalize().unwrap();
    std::fs::write(extra.join("q.h"), "int q;\n").unwrap();
    let mut env = real_host_step_env();
    let real = host_kiln_clangxx();
    let _ = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -iquote '{}' \"$@\"\n", real.display(), extra.display()),
    );
    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_real_preflight(&env);
    assert!(!ok, "oracle `-iquote` directory not in Kiln must fail preflight:\n{text}");
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM")
            && text.contains("quote directories")
            && text.contains(&extra.display().to_string()),
        "preflight must report identity and the non-empty quote search directory:\n{text}"
    );
}

/// WP-257 FR2 MF-2 (kills MG): any relative or empty `PATH` entry (`rel/bin`,
/// `.`, `::`, leading `:`, trailing `:`, empty `PATH=""`) makes Kiln's LLVM
/// selection depend on working directory (repo root vs each transform test
/// tree) and MUST fail preflight closed.
#[test]
fn wp257_relative_path_entry_fails_preflight() {
    let host = FakeHost::complete("wp257-mf2-relpath");
    let base_bin = host.bin_dir.to_string_lossy().into_owned();
    let cases = [
        ("relative-dir", format!("rel/bin:{base_bin}"), "rel/bin"),
        ("dot-dir", format!("{base_bin}:."), "."),
        ("empty-middle", format!("{base_bin}::/usr/bin"), "<empty>"),
        ("leading-colon", format!(":{base_bin}"), "<empty>"),
        ("trailing-colon", format!("{base_bin}:"), "<empty>"),
        ("all-empty", String::new(), "<empty>"),
    ];
    for (tag, bad_path, expect_entry) in cases {
        let mut env = host.step_env();
        env.set_gate_var("PATH", std::ffi::OsStr::new(&bad_path));
        let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        let failures = ci::check_preflight(&info, &env);
        assert!(
            failures.iter().any(|m| {
                m.contains("PATH contains relative or empty entries") && m.contains(expect_entry)
            }),
            "{tag}: bad PATH `{bad_path}` must fail preflight naming `{expect_entry}`: {failures:?}"
        );
    }

    // Real-host end-to-end check: prepending a relative `rel/bin` entry fails
    // real preflight even when all host tools are otherwise valid.
    let mut real_env = real_host_step_env();
    let sys = gate_lookup_var(&real_env, "PATH").unwrap();
    let mut rel_path = OsString::from("rel/bin:");
    rel_path.push(&sys);
    real_env.set_gate_var("PATH", rel_path);
    let (ok, text) = run_real_preflight(&real_env);
    assert!(!ok, "relative PATH entry on real host must fail preflight:\n{text}");
    assert!(
        text.contains("PATH contains relative or empty entries") && text.contains("rel/bin"),
        "{text}"
    );
}

/// WP-257 FR2 variant probes across both bug classes ("a preflight claim no
/// test pins" and "the gate describes a toolchain other than the transform's"):
/// 1. Extra trailing/middle system dir in `<...>` fails preflight.
/// 2. Duplicate system dir in `<...>` fails preflight.
/// 3. Swapped C system dir order fails preflight.
/// 4. `-stdlib=libc++`-only `-idirafter` and `-iquote` fail preflight.
/// 5. Real wrapper `-I <dir>`, `-isystem <dir>`, and `CPATH=<dir>` fail
///    preflight; `C_INCLUDE_PATH=<dir>` is ignored by `clang++ -x c++` (C-only)
///    and passes.
#[test]
fn wp257_fr2_bug_class_variant_probes() {
    let base = Fixture::empty("wp257-fr2-variants");
    let s1 = base.path("sys1");
    let s2 = base.path("sys2");
    let s3 = base.path("sys3");
    let lstd = base.path("c++/14");
    for d in [&s1, &s2, &s3, &lstd] {
        std::fs::create_dir_all(d).unwrap();
    }
    let (s1, s2, s3, lstd) = (
        s1.canonicalize().unwrap(),
        s2.canonicalize().unwrap(),
        s3.canonicalize().unwrap(),
        lstd.canonicalize().unwrap(),
    );

    // 1-3. Extra trailing, extra middle, duplicate, and swapped C system dirs
    //      in oracle `<...>` all fail preflight.
    let (p1, p2, p3) = (s1.as_path(), s2.as_path(), s3.as_path());
    for (tag, oracle_sys) in [
        ("trail", [p1, p2, p3].as_slice()),
        ("mid", [p1, p3, p2].as_slice()),
        ("dup", [p1, p2, p1].as_slice()),
        ("cswap", [p2, p1].as_slice()),
    ] {
        let fails = wp257_fake_include_list_failures(
            &format!("wp257-fr2-{tag}"),
            &[&lstd],
            &[&lstd],
            None,
            Some((oracle_sys, &[p1, p2])),
            &[],
            "Kiln default search list",
        );
        assert!(!fails.is_empty(), "{tag}: mismatched system include dirs must fail preflight");
    }

    // 4. Real-host wrapper variants: `-I`, `-isystem`, `CPATH`, `C_INCLUDE_PATH`,
    //    and libc++-only `-idirafter`/`-iquote` all fail preflight (D3 identity +
    //    search-list comparison where lists differ).
    let real_clang = host_kiln_clangxx();
    let extra = base.path("extra_hdr");
    std::fs::create_dir_all(&extra).unwrap();
    for (tag, body, expect_list_needle) in [
        (
            "dash-I",
            format!("exec '{}' -I '{}' \"$@\"\n", real_clang.display(), extra.display()),
            Some("Kiln default search list"),
        ),
        (
            "dash-isystem",
            format!("exec '{}' -isystem '{}' \"$@\"\n", real_clang.display(), extra.display()),
            Some("Kiln default search list"),
        ),
        (
            "cpath",
            format!("CPATH='{}' exec '{}' \"$@\"\n", extra.display(), real_clang.display()),
            Some("Kiln default search list"),
        ),
        (
            "c-include-path",
            format!(
                "C_INCLUDE_PATH='{}' exec '{}' \"$@\"\n",
                extra.display(),
                real_clang.display()
            ),
            None,
        ),
        (
            "libcxx-only-idirafter",
            format!(
                "for a in \"$@\"; do if [ \"$a\" = -stdlib=libc++ ]; then exec '{}' -idirafter '{}' \"$@\"; fi; done\nexec '{}' \"$@\"\n",
                real_clang.display(),
                extra.display(),
                real_clang.display()
            ),
            Some("Kiln -stdlib=libc++ search list"),
        ),
        (
            "libcxx-only-iquote",
            format!(
                "for a in \"$@\"; do if [ \"$a\" = -stdlib=libc++ ]; then exec '{}' -iquote '{}' \"$@\"; fi; done\nexec '{}' \"$@\"\n",
                real_clang.display(),
                extra.display(),
                real_clang.display()
            ),
            Some("quote directories"),
        ),
    ] {
        let vf = Fixture::empty(&format!("wp257-fr2-{tag}"));
        let _ = write_script(&vf, "bin/clang++-19", &body);
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &vf.path("bin"));
        let (ok, text) = run_real_preflight(&env);
        assert!(!ok, "{tag}: wrapper must fail preflight:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM"),
            "{tag}: identity check must fire:\n{text}"
        );
        if let Some(needle) = expect_list_needle {
            assert!(text.contains(needle), "{tag}: expected `{needle}` in:\n{text}");
        }
    }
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

/// WP-256 fix round 1, review 256 SR (`spec/harness.md` §2 residue (6),
/// `docs/wp/WP-258.md`): the `test` step's runner is resolved from cargo's
/// configuration files by xtask itself and can differ from the one cargo
/// uses. A residue pin, real cargo, every `CARGO_TARGET_*_RUNNER` removed:
/// - R1: home `[target.<triple>] runner = A`, repo `cfg(all())` runner B:
///   cargo runs A, the gate B;
/// - R2: home `cfg(target_pointer_width = "64")` runner W: cargo runs W, the
///   gate none;
/// - R3: a parent directory's `[target.<triple>] runner = "rel/runA"`: cargo
///   runs `<parent>/rel/runA`, the gate `<repo>/rel/runA`;
/// - R4 (WP-256 FR1 variant V7): home `cfg(debug_assertions)` runner D: cargo
///   runs D, the gate none (it does not evaluate that predicate).
///
/// Each gives `ci: ok`. The gate's runner is read from the lines that run
/// `tiny`'s test binary (`cargo xtask` itself runs under cargo's runner).
/// WP-258 flips it: R1–R4 must fail closed.
#[test]
#[allow(clippy::too_many_lines, reason = "three real-cargo cases, each checked on both sides")]
fn wp256_residue_test_runner_diverges_from_cargo() {
    let f = Fixture::empty("wp256-residue-runner");
    let outer = f.root().canonicalize().unwrap();
    let target_dir = outer.join("target");
    std::fs::create_dir_all(&target_dir).unwrap();
    let triple = host_target_triple();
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
    // The tags of the runners that ran `tiny`'s test binary, in order.
    let tiny_tags = |log: &Path| -> Vec<String> {
        std::fs::read_to_string(log)
            .unwrap_or_default()
            .lines()
            .filter(|l| l.contains("/deps/tiny-"))
            .map(|l| l.split(' ').next().unwrap_or_default().to_owned())
            .collect()
    };

    // Each case: (cargo's tag, the gate's tag or none, the gate's header runner).
    let cases = ["R1", "R2", "R3", "R4"];
    for case in cases {
        let dir = outer.join(case);
        let repo = dir.join("repo");
        let cargo_home = dir.join("cargo_home");
        let log = dir.join("runner.log");
        std::fs::create_dir_all(&cargo_home).unwrap();
        write_fr3_real_cargo_workspace(&repo);
        let (cargo_tag, gate_tag, header): (&str, Option<&str>, String) = match case {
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
                ("A", Some("B"), b.display().to_string())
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
                ("W", None, "none".to_owned())
            }
            "R4" => {
                let d = dir.join("runD");
                runner(&d, "D", &log);
                std::fs::write(
                    cargo_home.join("config.toml"),
                    format!("[target.'cfg(debug_assertions)']\nrunner = \"{}\"\n", d.display()),
                )
                .unwrap();
                ("D", None, "none".to_owned())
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
                ("A-parent", Some("A-repo"), repo.join("rel/runA").display().to_string())
            }
        };

        // Cargo's choice: `cargo test -p tiny`.
        let _ = std::fs::remove_file(&log);
        let mut cmd = Command::new(&real_cargo);
        cmd.args(["test", "-q", "-p", "tiny"])
            .current_dir(&repo)
            .env("CARGO_HOME", &cargo_home)
            .env("CARGO_TARGET_DIR", &target_dir)
            .env_remove("CARGO_BUILD_TARGET")
            .env_remove("CARGO_BUILD_TARGET_DIR")
            .env_remove("MAKEFLAGS");
        for (k, _) in std::env::vars_os() {
            if let Some(ks) = k.to_str()
                && ks.starts_with("CARGO_TARGET_")
                && ks.ends_with("_RUNNER")
            {
                cmd.env_remove(&k);
            }
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "{case}: cargo test:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(tiny_tags(&log), [cargo_tag], "{case}: cargo's runner");

        // The gate's: `cargo xtask ci --step test`.
        let _ = std::fs::remove_file(&log);
        let out = wp256_real_cargo_ci(&repo, &cargo_home, &target_dir, &dir, &["test"], true);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{case}:\nstdout:\n{stdout}\nstderr:\n{stderr}");
        assert!(stdout.contains("ci: ok\n"), "{case}: {stdout}");
        assert!(stdout.contains(&format!("runner={header})")), "{case}: header:\n{stdout}");
        let want: Vec<&str> = gate_tag.into_iter().collect();
        assert_eq!(tiny_tags(&log), want, "{case}: the gate's runner");
        assert_ne!(gate_tag, Some(cargo_tag), "{case}: the residue is a divergence");
    }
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

/// WP-256 fix round 2, review 256r1 finding 1 (`spec/harness.md` §2 residue
/// (7)), real cargo, every runner variable removed. A tested package whose
/// build script cargo ran twice fails the `test` step with the refusal,
/// whatever the order of cargo's messages (it varied run to run and the
/// verdict flipped):
/// - R7: `p` is also `q`'s build dependency with feature `extra`
///   (resolver 2 runs `p`'s build script for each feature set);
/// - S2: the same features, an explicit `build.target` of the host (the
///   build script runs for host and for target).
///
/// And a doubled build script of a package whose tests are not run (`p`
/// not a default member) gives `ci: ok`.
#[test]
fn wp256_real_cargo_two_build_script_runs_fail_the_test_step() {
    let f = Fixture::empty("wp256-two-build-runs");
    let outer = f.root().canonicalize().unwrap();
    let target_dir = outer.join("target");
    std::fs::create_dir_all(&target_dir).unwrap();
    let triple = host_target_triple();
    let refusal =
        "ran its build script 2 times; cargo's messages do not say which run its tests belong to";
    for (case, default_members, extra, build_target, refused) in [
        ("R7", "\"tiny\", \"p\", \"q\"", true, false, true),
        ("S2", "\"tiny\", \"p\", \"q\"", false, true, true),
        ("untested-dep", "\"tiny\", \"q\"", true, false, false),
    ] {
        let dir = outer.join(case);
        let repo = dir.join("repo");
        let cargo_home = dir.join("cargo_home");
        std::fs::create_dir_all(&cargo_home).unwrap();
        std::fs::write(cargo_home.join("config.toml"), "").unwrap();
        write_wp256_build_dep_workspace(&repo, default_members, extra);
        if build_target {
            let cfg = repo.join(".cargo/config.toml");
            let text = format!(
                "{}\n[build]\ntarget = \"{triple}\"\n",
                std::fs::read_to_string(&cfg).unwrap()
            );
            std::fs::write(&cfg, text).unwrap();
        }
        let out = wp256_real_cargo_ci(&repo, &cargo_home, &target_dir, &dir, &["test"], true);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        if refused {
            assert_eq!(out.status.code(), Some(1), "{case}:\nstdout:\n{stdout}\nstderr:\n{stderr}");
            let line = stdout
                .lines()
                .find(|l| l.starts_with("error: package `") && l.ends_with(refusal))
                .unwrap_or_else(|| panic!("{case}: no refusal:\n{stdout}"));
            assert!(line.contains("/p#0.1.0`"), "{case}: {line}");
            assert!(stdout.contains("ci: FAILED (test)\n"), "{case}:\n{stdout}");
            assert!(!stdout.contains("own_run"), "{case}: no test runs:\n{stdout}");
        } else {
            assert_eq!(out.status.code(), Some(0), "{case}:\nstdout:\n{stdout}\nstderr:\n{stderr}");
            assert!(stdout.contains("ci: ok\n"), "{case}:\n{stdout}");
            assert!(!stdout.contains(refusal), "{case}:\n{stdout}");
        }
    }
}

// WP-275 (spec/harness.md §2.1): `--shard K/N` end to end with the fake
// cargo. Across the N slices of the `test` step every binary runs exactly
// once, the split binary's tests are each named by `--exact` in exactly
// one slice, the doc tests run in slice 1 only, and so does the `kiln`
// step's clippy; a slice that holds no binary passes.
#[test]
fn wp275_shards_run_each_binary_once() {
    let logged = |name: &str| format!("echo \"$*\" >> \"$(dirname \"$0\")/../markers/{name}.log\"");
    let split_body = format!(
        "[ \"$1\" = --list ] && {{ printf 'm::one: test\\nm::two: test\\nm::three: test\\n\\n3 tests, 0 benchmarks\\n'; exit 0; }}\n{}\n{SUMMARY_OF_NAMES}",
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
        "default = 10\n[fixed]\ntest = 5\n[split]\n\"fake_default::test::big\" = true\n\
         [binaries]\n\"fake_default::test::big\" = 30\n",
    );
    let n = 3;
    let mut outs = String::new();
    for k in 1..=n {
        let out = env
            .xtask_cmd(&["--step", "test", "--shard", &format!("{k}/{n}")], "")
            // The workspace root, so the fixture cost table is the one read.
            .env("CARGO_MANIFEST_DIR", env.f.path("xtask"))
            .output()
            .unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert_eq!(out.status.code(), Some(0), "{stdout}");
        assert!(stdout.contains(&format!("test: shard {k}/{n}: ")), "{stdout}");
        outs.push_str(&stdout);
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
        assert!(words.contains(&"--exact"), "{line}: in\n{}\n{outs}", read("big"));
        exact.extend(words[1..].iter().filter(|w| !w.starts_with("--")).map(|w| (*w).to_owned()));
    }
    exact.sort();
    assert_eq!(exact, vec!["m::one", "m::three", "m::two"]);
    let cargo_log = std::fs::read_to_string(&env.log).unwrap();
    assert_eq!(cargo_log.lines().filter(|l| l.starts_with("test --doc")).count(), 1, "{cargo_log}");

    // The kiln step: one binary, so slices 2 and 3 hold none and pass; the
    // clippy runs once, in slice 1.
    std::fs::write(&env.log, "").unwrap();
    for k in 1..=n {
        let out = env
            .xtask_cmd(&["--step", "kiln", "--shard", &format!("{k}/{n}")], "")
            // The workspace root, so the fixture cost table is the one read.
            .env("CARGO_MANIFEST_DIR", env.f.path("xtask"))
            .output()
            .unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert_eq!(out.status.code(), Some(0), "{stdout}");
        if k > 1 {
            assert!(stdout.contains("kiln: note: this slice holds no binary"), "{stdout}");
        }
    }
    let cargo_log = std::fs::read_to_string(&env.log).unwrap();
    assert_eq!(cargo_log.lines().filter(|l| l.starts_with("clippy")).count(), 1, "{cargo_log}");
    assert_eq!(cargo_log.lines().filter(|l| l.starts_with("test --doc")).count(), 1, "{cargo_log}");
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
    let body = "[ \"$1\" = --list ] && { printf 'm::one: test\\nm::two: test\\nm::three: test\\nm::four: test\\n\\n4 tests, 0 benchmarks\\n'; exit 0; }\n\
         echo 'test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s'\n";
    let env = FakeEnv::new("wp275-count", &[("big", body)]);
    env.f.write(
        "bench/ci-shards.toml",
        "default = 10\n[fixed]\ntest = 5\n[split]\n\"fake_default::test::big\" = true\n",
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
             if [ \"$1\" = metadata ]; then cat '{meta}'; exit 0; fi\n\
             if [ \"$1\" = test ] && [ \"$2\" = --no-run ]; then cat '{test}'; exit 0; fi\n\
             exit 0\n",
            seen = seen.display(),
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

fn write_profile_precedence_fixture(f: &Fixture) {
    f.write("xtask/Cargo.toml", "[package]\nname = \"xtask\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[dependencies]\nprofile_fixture = { path = \"../profile_fixture\" }\n");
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
    f.write(
        "xtask/src/main.rs",
        r#"fn main() {
    use std::io::Write;
    use std::os::unix::ffi::OsStrExt;
    profile_fixture::assert_profile();
    let mut stdout = std::io::stdout().lock();
    for (key, value) in std::env::vars_os() {
        stdout.write_all(key.as_bytes()).unwrap();
        stdout.write_all(b"=").unwrap();
        stdout.write_all(value.as_bytes()).unwrap();
        stdout.write_all(b"\0").unwrap();
    }
}"#,
    );
}

/// §2.1. A real gate run exercises its dev-profile environment probe, then
/// test-profile libtest and doctests, against each source of Cargo profiles.
#[test]
fn wp275_gate_pins_the_profile_against_cargo_overrides() {
    let f = Fixture::empty("wp275-profile-precedence");
    let manifest = "[workspace]\nmembers = [\"xtask\", \"profile_fixture\"]\ndefault-members = [\"profile_fixture\"]\nresolver = \"3\"\n";
    write_profile_precedence_fixture(&f);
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

/// WP-257 FR3 (Design 257r §6, kills M-SLOT): a `clang++-19` wrapper adding
/// `-nobuiltininc` changes the oracle's verdict on `#include <stddef.h>`
/// (wrapper rejects, real accepts) and MUST fail preflight with BOTH the
/// identity message AND the builtin-slot message.
#[test]
fn wp257_oracle_nobuiltininc_fails_preflight() {
    let f = Fixture::empty("wp257-257r-nobuiltininc");
    let real = host_kiln_clangxx();
    let wrapper = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -nobuiltininc \"$@\"\n", real.display()),
    );
    f.write("t.cpp", "#include <stddef.h>\nint x = sizeof(size_t);\n");
    let tmp = f.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let real_out =
        xtask::transform::oracles::clang_command(&real, &["t.cpp"], f.root(), &tmp, None)
            .output()
            .unwrap();
    assert!(real_out.status.success(), "real clang++ accepts <stddef.h>: {real_out:?}");
    let wrap_out =
        xtask::transform::oracles::clang_command(&wrapper, &["t.cpp"], f.root(), &tmp, None)
            .output()
            .unwrap();
    assert!(!wrap_out.status.success(), "nobuiltininc wrapper must reject <stddef.h>");

    let mut env = real_host_step_env();
    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_real_preflight(&env);
    assert!(!ok, "wrapper adding -nobuiltininc must fail preflight:\n{text}");
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM")
            && text.contains("empty builtin slot"),
        "preflight must report BOTH identity and empty builtin slot:\n{text}"
    );
}

/// WP-257 FR3 (Design 257r §6, kills M-ID): a `clang++-19` wrapper adding
/// `-resource-dir D` (with `D/include/only_in_res.h`) changes the oracle's
/// verdict (wrapper accepts `#include <only_in_res.h>`, real rejects), while
/// both sides' marked search lists still compare EQUAL (the moved resource
/// include dir sits in the single builtin slot). Preflight MUST fail with the
/// identity message ONLY.
#[test]
fn wp257_oracle_moved_resource_dir_fails_preflight() {
    let f = Fixture::empty("wp257-257r-moved-resdir");
    let real = host_kiln_clangxx();
    let fake_res = f.path("moved-res");
    let fake_res_inc = fake_res.join("include");
    std::fs::create_dir_all(&fake_res_inc).unwrap();
    std::fs::write(fake_res_inc.join("only_in_res.h"), "int from_moved_res = 7;\n").unwrap();
    let wrapper = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -resource-dir '{}' \"$@\"\n", real.display(), fake_res.display()),
    );
    f.write("t.cpp", "#include <only_in_res.h>\nint main() { return from_moved_res; }\n");
    let tmp = f.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let wrap_out =
        xtask::transform::oracles::clang_command(&wrapper, &["t.cpp"], f.root(), &tmp, None)
            .output()
            .unwrap();
    assert!(wrap_out.status.success(), "moved -resource-dir wrapper accepts: {wrap_out:?}");
    let real_out =
        xtask::transform::oracles::clang_command(&real, &["t.cpp"], f.root(), &tmp, None)
            .output()
            .unwrap();
    assert!(!real_out.status.success(), "real clang++ rejects <only_in_res.h>");

    let mut env = real_host_step_env();
    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_real_preflight(&env);
    assert!(!ok, "moved -resource-dir wrapper must fail preflight:\n{text}");
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM"),
        "identity check must fire:\n{text}"
    );
    // The marked search lists compare EQUAL because the moved `<D>/include` is
    // removed by `-nobuiltininc` at the exact same slot; identity is the ONLY
    // check catching this wrapper (kills M-ID).
    assert!(
        !text.contains("differs from clang oracle")
            && !text.contains("empty builtin slot")
            && !text.contains("quote directories")
            && !text.contains("search lists could not be probed"),
        "search lists must compare equal so identity is the sole check firing:\n{text}"
    );
}

/// WP-257 FR3 (Design 257r §6): a `clang++-19` wrapper setting a relative
/// `CPATH=zz_rel` (`zz_rel` absent from the repo root, present in a transform
/// test tree) changes the oracle's verdict in the test tree while changing no
/// search list at the repo root. Preflight MUST fail with the identity message.
#[test]
fn wp257_relative_cpath_entry_fails_preflight() {
    let f = Fixture::empty("wp257-257r-rel-cpath");
    let real = host_kiln_clangxx();
    let wrapper = write_script(
        &f,
        "bin/clang++-19",
        &format!("CPATH=zz_rel exec '{}' \"$@\"\n", real.display()),
    );
    let tree = f.path("tree");
    std::fs::create_dir_all(tree.join("zz_rel")).unwrap();
    std::fs::write(tree.join("zz_rel/only_rel.h"), "int from_rel = 1;\n").unwrap();
    std::fs::write(tree.join("t.cpp"), "#include <only_rel.h>\nint main() { return from_rel; }\n")
        .unwrap();
    let tmp = f.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let wrap_out =
        xtask::transform::oracles::clang_command(&wrapper, &["t.cpp"], &tree, &tmp, None)
            .output()
            .unwrap();
    assert!(wrap_out.status.success(), "CPATH=zz_rel wrapper accepts in tree: {wrap_out:?}");
    let real_out = xtask::transform::oracles::clang_command(&real, &["t.cpp"], &tree, &tmp, None)
        .output()
        .unwrap();
    assert!(!real_out.status.success(), "real clang++ rejects <only_rel.h>");

    let mut env = real_host_step_env();
    prepend_gate_path(&mut env, &f.path("bin"));
    let (ok, text) = run_real_preflight(&env);
    assert!(!ok, "wrapper exporting relative CPATH=zz_rel must fail preflight:\n{text}");
    assert!(
        text.contains("is not the clang++ of Kiln's selected LLVM"),
        "identity check must catch relative CPATH wrapper:\n{text}"
    );
}

/// WP-257 FR3 (Design 257r §6, kills M-ENV & M-CFG): with no wrapper and
/// `CPATH`, `CPLUS_INCLUDE_PATH`, `CCC_OVERRIDE_OPTIONS` exported in the
/// caller:
/// (a) a stand-in started by `oracles::clang_command` sees `TMPDIR` and
///     nothing else, and `--no-default-config` as its first argument;
/// (b) the real `clang++-19` through `clang_command` (and via direct `xtask
///     transform --clang-lint` with those variables exported in the caller)
///     rejects `#include <only_rel.h>` with `CPATH=zz_rel` and `zz_rel` present;
/// (c) with `--config-user-dir=<dir>` holding `clang++.cfg` defining a macro,
///     `clang_command`'s `--no-default-config` prevents the macro from being
///     defined (while omitting `--no-default-config` defines it).
#[test]
#[allow(clippy::too_many_lines, reason = "verifies D1 parts (a), (b), and (c) end-to-end")]
fn wp257_oracle_spawn_has_exact_environment() {
    let f = Fixture::empty("wp257-257r-exact-env");
    let real = host_kiln_clangxx();
    let tmp = f.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();

    // (a) Compiled stand-in started by `oracles::clang_command` sees ONLY `TMPDIR`
    //     and `--no-default-config` first (kills M-ENV & M-CFG).
    let dumps = f.path("dumps");
    std::fs::create_dir_all(&dumps).unwrap();
    let standin = write_fake_cargo(
        &f,
        "standin-clang",
        &format!("dump_env_seq={}|standin\n", dumps.display()),
    );
    let out_a =
        xtask::transform::oracles::clang_command(&standin, &["t.cpp"], f.root(), &tmp, None)
            .output()
            .unwrap();
    assert!(out_a.status.success(), "{out_a:?}");
    let seen_a = ci::parse_nul_env(&std::fs::read(dumps.join("standin-0.env")).unwrap()).unwrap();
    assert_eq!(
        seen_a.len(),
        1,
        "clang_command must clear caller env leaving ONLY TMPDIR, got: {seen_a:?}"
    );
    assert_eq!(
        seen_a.get(std::ffi::OsStr::new("TMPDIR")).map(PathBuf::from).as_deref(),
        Some(tmp.as_path()),
        "TMPDIR must be set to tmp: {seen_a:?}"
    );
    let raw_args = std::fs::read(dumps.join("standin-0.args")).unwrap();
    let argv: Vec<String> = raw_args
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect();
    assert_eq!(
        argv.first().map(String::as_str),
        Some("--no-default-config"),
        "first arg of clang_command must be --no-default-config: {argv:?}"
    );

    // (b) Real `clang++-19` via direct `xtask transform --clang-lint` with
    //     `CPATH=zz_rel`, `CPLUS_INCLUDE_PATH=<abs>`, `C_INCLUDE_PATH=<abs>`,
    //     `CCC_OVERRIDE_OPTIONS="# +-E"` exported in the caller's environment
    //     still rejects `#include <only_rel.h>` even when `zz_rel/only_rel.h`
    //     exists inside the test tree!
    let ws = f.path("direct_ws");
    let area = ws.join("tests/transform/migrate/cpath_probe");
    std::fs::create_dir_all(area.join("pre/zz_rel")).unwrap();
    std::fs::create_dir_all(area.join("post/zz_rel")).unwrap();
    let abs_inc = f.path("abs_inc");
    std::fs::create_dir_all(&abs_inc).unwrap();
    std::fs::write(abs_inc.join("only_abs.h"), "int from_abs = 2;\n").unwrap();
    std::fs::write(area.join("pre/zz_rel/only_rel.h"), "int from_rel = 1;\n").unwrap();
    std::fs::write(area.join("post/zz_rel/only_rel.h"), "int from_rel = 1;\n").unwrap();
    std::fs::write(
        area.join("test.txt"),
        "spec: namespace-migration §5.1\nrun: migrate --from a --to b\nstate: verified\n",
    )
    .unwrap();
    std::fs::write(area.join("why.md"), "D1 env probe.\n").unwrap();
    std::fs::write(area.join("expect.txt"), "state verified\n").unwrap();
    std::fs::write(
        area.join("pre/a.cpp"),
        "#include <only_rel.h>\nnamespace a { int f() { return from_rel; } }\n",
    )
    .unwrap();
    std::fs::write(
        area.join("post/a.cpp"),
        "#include <only_rel.h>\nnamespace b { int f() { return from_rel; } }\n",
    )
    .unwrap();
    // Control: raw `clang++` WITH `CPATH=zz_rel` accepts `pre/a.cpp`.
    let ctrl_b = Command::new(&real)
        .args(["-fsyntax-only", "a.cpp"])
        .current_dir(area.join("pre"))
        .env("CPATH", "zz_rel")
        .output()
        .unwrap();
    assert!(ctrl_b.status.success(), "control: raw clang++ with CPATH=zz_rel accepts");
    // Direct `xtask transform --clang-lint` with CPATH/CPLUS_INCLUDE_PATH/C_INCLUDE_PATH/CCC_OVERRIDE_OPTIONS
    // MUST reject `pre/a.cpp` (cannot see `only_rel.h`, and `CCC_OVERRIDE_OPTIONS` does not turn off checking).
    let out_b = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["transform", "--clang-lint"])
        .current_dir(&ws)
        .env("CARGO_MANIFEST_DIR", ws.join("xtask"))
        .env("SLIP_CLANG", &real)
        .env("SLIP_TEST_ROOT", f.root())
        .env("CPATH", "zz_rel")
        .env("CPLUS_INCLUDE_PATH", &abs_inc)
        .env("C_INCLUDE_PATH", &abs_inc)
        .env("CCC_OVERRIDE_OPTIONS", "# +-E")
        .output()
        .unwrap();
    assert!(
        !out_b.status.success(),
        "direct xtask transform must reject <only_rel.h> despite caller CPATH/CCC_OVERRIDE_OPTIONS:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out_b.stdout),
        String::from_utf8_lossy(&out_b.stderr)
    );
    let out_b_text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out_b.stdout),
        String::from_utf8_lossy(&out_b.stderr)
    );
    assert!(
        out_b_text.contains("only_rel.h"),
        "expected missing header error for only_rel.h:\n{out_b_text}"
    );

    // (c) `--config-user-dir=<dir>` holding `clang++.cfg` defining `ZZ_CFG_MACRO`:
    //     with `clang_command` (`--no-default-config` first), the macro is NOT
    //     defined; without `--no-default-config` (control), it IS defined!
    let cfg_dir = f.path("user_cfg");
    std::fs::create_dir_all(&cfg_dir).unwrap();
    std::fs::write(cfg_dir.join("clang++.cfg"), "-DZZ_CFG_MACRO=1\n").unwrap();
    let cfg_src = f.path("cfg_check.cpp");
    std::fs::write(
        &cfg_src,
        "#ifdef ZZ_CFG_MACRO\n#error config file was read\n#endif\nint ok = 0;\n",
    )
    .unwrap();
    let cfg_flag = format!("--config-user-dir={}", cfg_dir.display());
    // Control: without `--no-default-config`, clang reads `clang++.cfg` and errors.
    let ctrl_c = Command::new(&real)
        .args([cfg_flag.as_str(), "-fsyntax-only", "cfg_check.cpp"])
        .current_dir(f.root())
        .output()
        .unwrap();
    assert!(
        !ctrl_c.status.success(),
        "control: clang++ without --no-default-config must read clang++.cfg"
    );
    // Through `clang_command`: `--no-default-config` comes first, so `ZZ_CFG_MACRO` is NOT defined!
    let out_c = xtask::transform::oracles::clang_command(
        &real,
        &[cfg_flag.as_str(), "cfg_check.cpp"],
        f.root(),
        &tmp,
        None,
    )
    .output()
    .unwrap();
    assert!(
        out_c.status.success(),
        "clang_command must suppress clang++.cfg via --no-default-config:\nstderr: {}",
        String::from_utf8_lossy(&out_c.stderr)
    );
}

/// WP-257 FR3 (Design 257r §6, kills M-SHAPE): a stand-in `clang++-19` records
/// EVERY preflight run; every single invocation MUST have `--no-default-config`
/// first, `-fsyntax-only`, and ONLY `TMPDIR` in its environment.
#[test]
fn wp257_preflight_probes_use_the_oracle_spawn() {
    let host = FakeHost::complete("wp257-257r-probe-shape");
    let dumps = host.f.path("probe_dumps");
    std::fs::create_dir_all(&dumps).unwrap();
    // Move original stub to `fake_bin/clang++-19.sh` and front `fake_bin/clang++-19`
    // with compiled `fake-cargo` recording exact pre-shell env + argv for every run!
    let orig_script = std::fs::read_to_string(host.f.path("fake_bin/clang++-19")).unwrap();
    std::fs::remove_file(host.f.path("fake_bin/clang++-19")).unwrap();
    let inner_body = orig_script
        .strip_prefix("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n")
        .expect("stub header");
    let inner = write_script(&host.f, "fake_bin/clang++-19.sh", inner_body);
    let standin = write_fake_cargo(
        &host.f,
        "fake_bin/clang++-19",
        &format!("dump_env_seq={}|preflight-oracle\nexec={}\n", dumps.display(), inner.display()),
    );
    let standin_real = standin.canonicalize().unwrap();
    host.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
        json_escape(&host.llvm_dir.to_string_lossy()),
        json_escape(&standin_real.to_string_lossy()),
        json_escape(&host.libcxx_dir.to_string_lossy()),
        json_escape(&host.libcxx_dir.to_string_lossy()),
        json_escape(&host.gcc_dir.to_string_lossy()),
        json_escape(&host.libstdcxx_dir.to_string_lossy()),
        json_escape(&host.resource_dir.to_string_lossy()),
        host.default_search_json(),
    ));
    let mut env = host.step_env();
    env.set_gate_var("TERM", "xterm-must-not-reach-oracle");
    let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
    let failures = ci::check_preflight(&info, &env);
    assert!(failures.is_empty(), "stand-in preflight must pass: {failures:?}");

    let mut count = 0usize;
    for idx in 0.. {
        let ep = dumps.join(format!("preflight-oracle-{idx}.env"));
        if !ep.is_file() {
            break;
        }
        count += 1;
        let ap = dumps.join(format!("preflight-oracle-{idx}.args"));
        let seen = ci::parse_nul_env(&std::fs::read(&ep).unwrap()).unwrap();
        let raw_args = std::fs::read(&ap).unwrap();
        let argv: Vec<String> = raw_args
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();
        assert_eq!(
            argv.first().map(String::as_str),
            Some("--no-default-config"),
            "probe {idx} must pass --no-default-config first: {argv:?}"
        );
        assert!(
            argv.iter().any(|a| a == "-fsyntax-only"),
            "probe {idx} must pass -fsyntax-only: {argv:?}"
        );
        assert_eq!(
            seen.len(),
            1,
            "probe {idx} must receive ONLY TMPDIR in env, got {seen:?} (argv={argv:?})"
        );
        assert!(seen.contains_key(std::ffi::OsStr::new("TMPDIR")));
    }
    assert_eq!(count, 4, "preflight must run clang++-19 exactly 4 times (all via clang_command)");
}

/// WP-257 FR3 (Design 257r §6, kills M-SLOT, M-SLOT2, M-PURE): fake host with
/// identity satisfied tests every builtin-slot edge case:
/// - oracle has no builtin entry -> fail
/// - Kiln has no builtin entry -> fail
/// - slot before C++ directories -> fail
/// - slot after `/usr/local/include` -> fail
/// - slot last (after `/usr/include`) -> fail
/// - two separate builtin runs on one side -> fail
/// - `-nobuiltininc` list is a reordering (not a pure removal) -> fail
/// - Kiln's run of 2 vs oracle's run of 1 at the exact same slot -> pass!
#[test]
#[allow(clippy::too_many_lines, reason = "covers all 8 Design 257r §6 builtin-slot cases")]
fn wp257_builtin_slot_is_compared() {
    let f = Fixture::empty("wp257-257r-slot");
    let mk = |rel: &str| {
        let p = f.path(rel);
        std::fs::create_dir_all(&p).unwrap();
        p.canonicalize().unwrap()
    };
    let cxx = mk("inc/c++/14");
    let lc = mk("llvm/include/c++/v1");
    std::fs::write(lc.join("ranges"), "//\n").unwrap();
    let kb1 = mk("res/include-clang22");
    let kb2 = mk("res/include");
    let ob1 = mk("llvm/lib/clang/19/include");
    let ob2 = mk("llvm/lib/clang/19/extra-builtin");
    let local = mk("usr_local_inc");
    let usr = mk("usr_inc");

    let run_case = |tag: &str,
                    oracle_def_with: &[&Path],
                    oracle_def_without: &[&Path],
                    kiln_def_with: &[&Path],
                    kiln_def_without: &[&Path]|
     -> Vec<String> {
        let host = FakeHost::complete(tag);
        let fmt_lines = |dirs: &[&Path]| -> String {
            use std::fmt::Write as _;
            let mut s = String::new();
            for d in dirs {
                let _ = write!(s, " {}\\n", d.display());
            }
            s
        };
        let fmt_json = |dirs: &[&Path]| -> String {
            dirs.iter()
                .map(|d| format!("\"{}\"", json_escape(&d.to_string_lossy())))
                .collect::<Vec<_>>()
                .join(",")
        };
        let clangxx = replace_fixture_script(
            &host.f,
            "fake_bin/clang++-19",
            &format!(
                "is_lc=0; no_b=0\n\
                 for a in \"$@\"; do\n\
                   case \"$a\" in -stdlib=libc++) is_lc=1 ;; -nobuiltininc) no_b=1 ;; esac\n\
                 done\n\
                 printf 'Debian clang version 19.1.7 (fake)\\nSelected GCC installation: {g}\\n#include \"...\" search starts here:\\n#include <...> search starts here:\\n' >&2\n\
                 if [ \"$is_lc\" = 1 ]; then\n\
                   printf ' {lc}\\n' >&2\n\
                   if [ \"$no_b\" = 0 ]; then printf ' {ob1}\\n' >&2; fi\n\
                   printf ' {local}\\n {usr}\\n' >&2\n\
                 elif [ \"$no_b\" = 0 ]; then\n\
                   printf '{odw}' >&2\n\
                 else\n\
                   printf '{odwo}' >&2\n\
                 fi\n\
                 printf 'End of search list.\\n' >&2\n\
                 exit 0\n",
                g = host.gcc_dir.display(),
                lc = lc.display(),
                ob1 = ob1.display(),
                local = local.display(),
                usr = usr.display(),
                odw = fmt_lines(oracle_def_with),
                odwo = fmt_lines(oracle_def_without),
            ),
        )
        .canonicalize()
        .unwrap();
        let search_json = format!(
            r#"[{{"flags":[],"quote":[],"angled":[{kdw}]}},{{"flags":["-nobuiltininc"],"quote":[],"angled":[{kdwo}]}},{{"flags":["-stdlib=libc++"],"quote":[],"angled":["{lc}","{kb1}","{kb2}","{local}","{usr}"]}},{{"flags":["-stdlib=libc++","-nobuiltininc"],"quote":[],"angled":["{lc}","{local}","{usr}"]}}]"#,
            kdw = fmt_json(kiln_def_with),
            kdwo = fmt_json(kiln_def_without),
            lc = json_escape(&lc.to_string_lossy()),
            kb1 = json_escape(&kb1.to_string_lossy()),
            kb2 = json_escape(&kb2.to_string_lossy()),
            local = json_escape(&local.to_string_lossy()),
            usr = json_escape(&usr.to_string_lossy()),
        );
        host.write_toolchain_json(&format!(
            r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
            json_escape(&host.llvm_dir.to_string_lossy()),
            json_escape(&clangxx.to_string_lossy()),
            json_escape(&lc.to_string_lossy()),
            json_escape(&lc.to_string_lossy()),
            json_escape(&host.gcc_dir.to_string_lossy()),
            json_escape(&cxx.to_string_lossy()),
            json_escape(&host.resource_dir.to_string_lossy()),
            search_json,
        ));
        let env = host.step_env();
        let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        ci::check_preflight(&info, &env)
    };

    let (cxx, kb1, kb2, ob1, ob2, local, usr) = (
        cxx.as_path(),
        kb1.as_path(),
        kb2.as_path(),
        ob1.as_path(),
        ob2.as_path(),
        local.as_path(),
        usr.as_path(),
    );

    // Passing case: Kiln's run of 2 vs oracle's run of 1 at the exact same slot!
    let pass = run_case(
        "wp257-slot-pass",
        &[cxx, ob1, local, usr],
        &[cxx, local, usr],
        &[cxx, kb1, kb2, local, usr],
        &[cxx, local, usr],
    );
    assert!(pass.is_empty(), "Kiln 2-entry vs oracle 1-entry at same slot must pass: {pass:?}");

    // 1. Oracle has no builtin entry.
    let f1 = run_case(
        "wp257-slot-no-oracle",
        &[cxx, local, usr],
        &[cxx, local, usr],
        &[cxx, kb1, kb2, local, usr],
        &[cxx, local, usr],
    );
    assert!(f1.iter().any(|m| m.contains("empty builtin slot")), "{f1:?}");

    // 2. Kiln has no builtin entry.
    let f2 = run_case(
        "wp257-slot-no-kiln",
        &[cxx, ob1, local, usr],
        &[cxx, local, usr],
        &[cxx, local, usr],
        &[cxx, local, usr],
    );
    assert!(f2.iter().any(|m| m.contains("empty builtin slot")), "{f2:?}");

    // 3. Slot before C++ directories (kills M-SLOT2).
    let f3 = run_case(
        "wp257-slot-before-cxx",
        &[ob1, cxx, local, usr],
        &[cxx, local, usr],
        &[cxx, kb1, kb2, local, usr],
        &[cxx, local, usr],
    );
    assert!(f3.iter().any(|m| m.contains("Kiln default search list")), "{f3:?}");

    // 4. Slot after `/usr/local/include` (kills M-SLOT2).
    let f4 = run_case(
        "wp257-slot-after-local",
        &[cxx, local, ob1, usr],
        &[cxx, local, usr],
        &[cxx, kb1, kb2, local, usr],
        &[cxx, local, usr],
    );
    assert!(f4.iter().any(|m| m.contains("Kiln default search list")), "{f4:?}");

    // 5. Slot last (after `/usr/include`, kills M-SLOT2).
    let f5 = run_case(
        "wp257-slot-last",
        &[cxx, local, usr, ob1],
        &[cxx, local, usr],
        &[cxx, kb1, kb2, local, usr],
        &[cxx, local, usr],
    );
    assert!(f5.iter().any(|m| m.contains("Kiln default search list")), "{f5:?}");

    // 6. Two separate builtin runs on one side.
    let f6 = run_case(
        "wp257-slot-two-runs",
        &[cxx, ob1, local, ob2, usr],
        &[cxx, local, usr],
        &[cxx, kb1, kb2, local, usr],
        &[cxx, local, usr],
    );
    assert!(f6.iter().any(|m| m.contains("single contiguous run")), "{f6:?}");

    // 7. `-nobuiltininc` list is a reordering and not a pure removal (kills M-PURE).
    let f7 = run_case(
        "wp257-slot-reordered",
        &[cxx, ob1, local, usr],
        &[cxx, usr, local],
        &[cxx, kb1, kb2, local, usr],
        &[cxx, local, usr],
    );
    assert!(f7.iter().any(|m| m.contains("not a pure removal")), "{f7:?}");
}

/// WP-257 FR3 (Design 257r §6, kills M-TABLE): fake host with identity
/// satisfied checks that `search` must hold the exact 4 probe flag sets in
/// order, `quote` must be empty on Kiln's side, and `clangxx: null` fails closed.
#[test]
fn wp257_search_table_is_exact() {
    let run_with = |tag: &str, clangxx_json: Option<String>, search_json: String| -> Vec<String> {
        let host = FakeHost::complete(tag);
        let cxx_field = clangxx_json.unwrap_or_else(|| {
            format!("\"{}\"", json_escape(&host.clangxx_path.to_string_lossy()))
        });
        host.write_toolchain_json(&format!(
            r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":{cxx_field},"libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{search_json}}}"#,
            json_escape(&host.llvm_dir.to_string_lossy()),
            json_escape(&host.libcxx_dir.to_string_lossy()),
            json_escape(&host.libcxx_dir.to_string_lossy()),
            json_escape(&host.gcc_dir.to_string_lossy()),
            json_escape(&host.libstdcxx_dir.to_string_lossy()),
            json_escape(&host.resource_dir.to_string_lossy()),
        ));
        let env = host.step_env();
        let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        ci::check_preflight(&info, &env)
    };

    let base_host = FakeHost::complete("wp257-table-base");
    let e0 = format!(
        r#"{{"flags":[],"quote":[],"angled":["{}","{}","{}"]}}"#,
        json_escape(&base_host.libstdcxx_dir.to_string_lossy()),
        json_escape(&base_host.kiln_builtin.to_string_lossy()),
        json_escape(&base_host.sys_dir.to_string_lossy()),
    );
    let e1 = format!(
        r#"{{"flags":["-nobuiltininc"],"quote":[],"angled":["{}","{}"]}}"#,
        json_escape(&base_host.libstdcxx_dir.to_string_lossy()),
        json_escape(&base_host.sys_dir.to_string_lossy()),
    );
    let e2 = format!(
        r#"{{"flags":["-stdlib=libc++"],"quote":[],"angled":["{}","{}","{}"]}}"#,
        json_escape(&base_host.libcxx_dir.to_string_lossy()),
        json_escape(&base_host.kiln_builtin.to_string_lossy()),
        json_escape(&base_host.sys_dir.to_string_lossy()),
    );
    let e3 = format!(
        r#"{{"flags":["-stdlib=libc++","-nobuiltininc"],"quote":[],"angled":["{}","{}"]}}"#,
        json_escape(&base_host.libcxx_dir.to_string_lossy()),
        json_escape(&base_host.sys_dir.to_string_lossy()),
    );
    let extra = format!(
        r#"{{"flags":["-nostdinc"],"quote":[],"angled":["{}"]}}"#,
        json_escape(&base_host.sys_dir.to_string_lossy()),
    );

    // 1. Missing a flag set (only 3 entries).
    let f1 = run_with("wp257-table-missing", None, format!("[{e0},{e1},{e2}]"));
    assert!(f1.iter().any(|m| m.contains("Kiln search table")), "{f1:?}");

    // 2. One extra flag set (5 entries).
    let f2 = run_with("wp257-table-extra", None, format!("[{e0},{e1},{e2},{e3},{extra}]"));
    assert!(f2.iter().any(|m| m.contains("Kiln search table")), "{f2:?}");

    // 3. Wrong order (swapped entries 0 and 1).
    let f3 = run_with("wp257-table-order", None, format!("[{e1},{e0},{e2},{e3}]"));
    assert!(f3.iter().any(|m| m.contains("Kiln search table")), "{f3:?}");

    // 4. Non-empty `quote` on Kiln's side.
    let e0_quote = format!(
        r#"{{"flags":[],"quote":["/opt/kiln-quote"],"angled":["{}","{}","{}"]}}"#,
        json_escape(&base_host.libstdcxx_dir.to_string_lossy()),
        json_escape(&base_host.kiln_builtin.to_string_lossy()),
        json_escape(&base_host.sys_dir.to_string_lossy()),
    );
    let f4 = run_with("wp257-table-quote", None, format!("[{e0_quote},{e1},{e2},{e3}]"));
    assert!(f4.iter().any(|m| m.contains("quote directories")), "{f4:?}");

    // 5. `clangxx: null` fails closed.
    let f5 = run_with(
        "wp257-table-null-clangxx",
        Some("null".to_owned()),
        format!("[{e0},{e1},{e2},{e3}]"),
    );
    assert!(f5.iter().any(|m| m.contains("selected no LLVM installation")), "{f5:?}");
}

/// WP-257 FR3 (Design 257r §6): fake host verifies host-label membership —
/// a `libcxx_include_dirs` entry absent from Kiln's `-stdlib=libc++` search
/// list fails preflight, and a `libstdcxx_include_dirs` entry absent from
/// Kiln's default search list fails preflight.
#[test]
fn wp257_host_labels_are_in_the_compared_lists() {
    // 1. `libcxx_include_dirs` entry absent from `-stdlib=libc++` search list.
    let host1 = FakeHost::complete("wp257-label-libcxx");
    let ghost_lc = host1.f.path("ghost_libcxx");
    std::fs::create_dir_all(&ghost_lc).unwrap();
    let ghost_lc = ghost_lc.canonicalize().unwrap();
    host1.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}","{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
        json_escape(&host1.llvm_dir.to_string_lossy()),
        json_escape(&host1.clangxx_path.to_string_lossy()),
        json_escape(&host1.libcxx_dir.to_string_lossy()),
        json_escape(&ghost_lc.to_string_lossy()),
        json_escape(&host1.libcxx_dir.to_string_lossy()),
        json_escape(&host1.gcc_dir.to_string_lossy()),
        json_escape(&host1.libstdcxx_dir.to_string_lossy()),
        json_escape(&host1.resource_dir.to_string_lossy()),
        host1.default_search_json(),
    ));
    let env1 = host1.step_env();
    let info1 = ci::probe_host_with_cargo(host1.f.root(), host1.fake_cargo.as_os_str(), &env1);
    let f1 = ci::check_preflight(&info1, &env1);
    assert!(
        f1.iter().any(|m| {
            m.contains("`libcxx_include_dirs` label") && m.contains(&ghost_lc.display().to_string())
        }),
        "missing libcxx label must fail preflight: {f1:?}"
    );

    // 2. `libstdcxx_include_dirs` entry absent from default search list.
    let host2 = FakeHost::complete("wp257-label-libstdcxx");
    let ghost_std = host2.f.path("ghost_libstdcxx");
    std::fs::create_dir_all(&ghost_std).unwrap();
    let ghost_std = ghost_std.canonicalize().unwrap();
    host2.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":"{}","llvm_major":19,"clangxx":"{}","libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}","{}"],"resource_dir":"{}","search":{}}}"#,
        json_escape(&host2.llvm_dir.to_string_lossy()),
        json_escape(&host2.clangxx_path.to_string_lossy()),
        json_escape(&host2.libcxx_dir.to_string_lossy()),
        json_escape(&host2.libcxx_dir.to_string_lossy()),
        json_escape(&host2.gcc_dir.to_string_lossy()),
        json_escape(&ghost_std.to_string_lossy()),
        json_escape(&host2.libstdcxx_dir.to_string_lossy()),
        json_escape(&host2.resource_dir.to_string_lossy()),
        host2.default_search_json(),
    ));
    let env2 = host2.step_env();
    let info2 = ci::probe_host_with_cargo(host2.f.root(), host2.fake_cargo.as_os_str(), &env2);
    let f2 = ci::check_preflight(&info2, &env2);
    assert!(
        f2.iter().any(|m| {
            m.contains("`libstdcxx_include_dirs` label")
                && m.contains(&ghost_std.display().to_string())
        }),
        "missing libstdcxx label must fail preflight: {f2:?}"
    );
}

/// WP-257 FR3 (Option A ruling): when an LLVM prefix on `PATH` lacks `opt`,
/// real Kiln selects no LLVM (`llvm_dir: null`, `llvm_major: null`,
/// `clangxx: null`) and preflight fails naming what Kiln looked for
/// (`opt`, `llc`, `clang++`) and how to fix it (`llvm-19`).
#[test]
fn wp257_no_selected_llvm_fails_preflight_naming_the_tools() {
    let f = Fixture::empty("wp257-no-opt-llvm");
    let no_opt_llvm = f.path("llvm-19-no-opt");
    std::fs::create_dir_all(no_opt_llvm.join("lib/clang/19")).unwrap();
    std::fs::create_dir_all(no_opt_llvm.join("include/c++/v1")).unwrap();
    std::fs::write(no_opt_llvm.join("include/c++/v1/ranges"), "// fake\n").unwrap();
    let no_opt_llvm = no_opt_llvm.canonicalize().unwrap();
    // Has `llc`, `clang++`, `llvm-config`, but intentionally NO `opt`!
    for tool in ["llc", "clang++"] {
        let _ = write_script(&f, &format!("llvm-19-no-opt/bin/{tool}"), "exit 0\n");
    }
    let _ = write_script(
        &f,
        "llvm-19-no-opt/bin/llvm-config",
        &format!(
            "case \"$1\" in --version) echo 19.1.7;; --prefix) echo '{}';; *) exit 0;; esac\n",
            no_opt_llvm.display()
        ),
    );

    // 1. Real `slip toolchain --json` pointed at an `opt`-less LLVM prefix
    //    via `KILN_LLVM_DIR` fails closed naming the missing `bin/opt`.
    let real_env = real_host_step_env();
    let cargo = real_env.cargo();
    let built = test_runner::command_with_env(&cargo, &real_env.gate_env)
        .args(xtask::transform::BUILD_SLIP_ARGS)
        .current_dir(repo_root())
        .output()
        .expect("build slip");
    assert!(built.status.success(), "{built:?}");
    let slip_exe =
        xtask::transform::slip_from_cargo_messages(&String::from_utf8(built.stdout).unwrap())
            .expect("slip executable");
    let out = test_runner::command_with_env(&slip_exe, &real_env.gate_env)
        .env("KILN_LLVM_DIR", &no_opt_llvm)
        .env("PATH", no_opt_llvm.join("bin"))
        .args(["toolchain", "--json"])
        .current_dir(repo_root())
        .output()
        .expect("run slip toolchain --json");
    assert!(!out.status.success(), "explicit opt-less KILN_LLVM_DIR must fail closed: {out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("bin/opt"), "expected missing bin/opt in stderr:\n{stderr}");

    // 2. When Kiln selects no LLVM (`llvm_dir: null`, `llvm_major: null`,
    //    `clangxx: null`, as on a host whose PATH LLVM lacks `opt` and has no
    //    `/usr/lib/llvm-19/bin/opt`), preflight fails naming `opt`, `llc`,
    //    `clang++`, and `llvm-19`.
    let host = FakeHost::complete("wp257-no-opt-preflight");
    host.write_toolchain_json(&format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"llvm_dir":null,"llvm_major":null,"clangxx":null,"libcxx_include_base":"{}","libcxx_include_dirs":["{}"],"gcc":{{"path":"{}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":["{}"],"resource_dir":"{}","search":{}}}"#,
        json_escape(&host.libcxx_dir.to_string_lossy()),
        json_escape(&host.libcxx_dir.to_string_lossy()),
        json_escape(&host.gcc_dir.to_string_lossy()),
        json_escape(&host.libstdcxx_dir.to_string_lossy()),
        json_escape(&host.resource_dir.to_string_lossy()),
        host.default_search_json(),
    ));
    let env = host.step_env();
    let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
    let failures = ci::check_preflight(&info, &env);
    assert!(
        failures.iter().any(|m| {
            m.contains("selected no LLVM installation")
                && m.contains("opt")
                && m.contains("llc")
                && m.contains("clang++")
                && m.contains("llvm-19")
        }),
        "missing selected LLVM must name opt, llc, clang++, and llvm-19: {failures:#?}"
    );
}

/// WP-257 FR3 (Design 257r §6 variant probes): exercises every variant class
/// listed in Design 257r §6:
/// 1. Wrappers adding flags: `-nobuiltininc`, `-resource-dir`, `-D`, `-U`,
///    `-std=`, `-include`, `-imacros`, `-fms-extensions`, `--sysroot`,
///    `-isysroot`, `-ivfsoverlay`, `-working-directory`, `--config=<file>`.
/// 2. Wrappers setting env vars: relative `CPATH`, absolute `CPLUS_INCLUDE_PATH`,
///    `CCC_OVERRIDE_OPTIONS`.
/// 3. File identity: copy of real driver, hard link (on same fs), symlink to
///    another program (`clang-19`) -> ALL refused by identity; symlink to real
///    driver in another directory -> PASSES with unchanged verdicts!
/// 4. Kiln's side (`slip toolchain --json` direct): `KILN_RESOURCE_DIR` empty
///    dir (fails closed) and `predefines`-only dir (empty builtin run); fake
///    LLVM 19 prefix whose `bin/clang++` symlinks to real driver with different
///    `include/c++/v1` (identity passes, list fails) vs symlinked `include`
///    (passes!).
#[test]
#[allow(clippy::too_many_lines, reason = "covers the full Design 257r §6 variant probe matrix")]
fn wp257_fr3_design_257r_variant_probes() {
    let f = Fixture::empty("wp257-257r-variants");
    let real = host_kiln_clangxx();
    let real_tc = ci::parse_kiln_toolchain_json(host_slip_toolchain_json().as_bytes())
        .expect("host toolchain json");
    let real_llvm = real_tc.llvm_dir.as_ref().expect("host llvm_dir");

    // Helper files for flag wrappers.
    let hdr = f.path("inc.h");
    std::fs::write(&hdr, "#define ZZ_INC 1\n").unwrap();
    let cfg = f.path("extra.cfg");
    std::fs::write(&cfg, "-DZZ_CFG=1\n").unwrap();
    let res_d = f.path("res_d");
    std::fs::create_dir_all(res_d.join("include")).unwrap();
    let sr = f.path("empty_sr");
    std::fs::create_dir_all(&sr).unwrap();
    let wd = f.path("other_wd");
    std::fs::create_dir_all(&wd).unwrap();
    let vfs = f.path("vfs.yaml");
    std::fs::write(&vfs, "version: 0\nroots: []\n").unwrap();
    let abs_inc = f.path("abs_inc");
    std::fs::create_dir_all(&abs_inc).unwrap();

    // 1 & 2. Flag wrappers & env wrappers: EVERY ONE fails identity; list-changing
    //        ones ALSO fail list/builtin checks; non-list ones fail identity ONLY.
    let wrapper_cases: Vec<(&str, String, bool)> = vec![
        ("flag-nobuiltininc", format!("exec '{}' -nobuiltininc \"$@\"\n", real.display()), true),
        (
            "flag-resource-dir",
            format!("exec '{}' -resource-dir '{}' \"$@\"\n", real.display(), res_d.display()),
            false,
        ),
        ("flag-D", format!("exec '{}' -DZZ_D=1 \"$@\"\n", real.display()), false),
        ("flag-U", format!("exec '{}' -U__STDC__ \"$@\"\n", real.display()), false),
        ("flag-std", format!("exec '{}' -std=c++23 \"$@\"\n", real.display()), false),
        (
            "flag-include",
            format!("exec '{}' -include '{}' \"$@\"\n", real.display(), hdr.display()),
            false,
        ),
        (
            "flag-imacros",
            format!("exec '{}' -imacros '{}' \"$@\"\n", real.display(), hdr.display()),
            false,
        ),
        (
            "flag-fms-extensions",
            format!("exec '{}' -fms-extensions \"$@\"\n", real.display()),
            false,
        ),
        (
            "flag-sysroot",
            format!("exec '{}' --sysroot='{}' \"$@\"\n", real.display(), sr.display()),
            true,
        ),
        (
            "flag-isysroot",
            format!("exec '{}' -isysroot '{}' \"$@\"\n", real.display(), sr.display()),
            false,
        ),
        (
            "flag-ivfsoverlay",
            format!("exec '{}' -ivfsoverlay '{}' \"$@\"\n", real.display(), vfs.display()),
            false,
        ),
        (
            "flag-working-dir",
            format!("exec '{}' -working-directory '{}' \"$@\"\n", real.display(), wd.display()),
            false,
        ),
        (
            "flag-config",
            format!("exec '{}' --config='{}' \"$@\"\n", real.display(), cfg.display()),
            false,
        ),
        ("env-rel-cpath", format!("CPATH=zz_rel exec '{}' \"$@\"\n", real.display()), false),
        (
            "env-abs-cplus",
            format!(
                "CPLUS_INCLUDE_PATH='{}' exec '{}' \"$@\"\n",
                abs_inc.display(),
                real.display()
            ),
            true,
        ),
        (
            "env-ccc-override",
            format!("CCC_OVERRIDE_OPTIONS='# +-DZZ_CCC=1' exec '{}' \"$@\"\n", real.display()),
            false,
        ),
    ];

    for (tag, body, lists_also_fire) in wrapper_cases {
        let vf = Fixture::empty(&format!("wp257-v257r-{tag}"));
        let _ = write_script(&vf, "bin/clang++-19", &body);
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &vf.path("bin"));
        let (ok, text) = run_real_preflight(&env);
        assert!(!ok, "{tag}: wrapper must fail preflight:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM"),
            "{tag}: identity must fire:\n{text}"
        );
        let list_fired = text.contains("differs from clang oracle")
            || text.contains("empty builtin slot")
            || text.contains("quote directories")
            || text.contains("search lists could not be probed");
        assert_eq!(
            list_fired, lists_also_fire,
            "{tag}: expected lists_also_fire={lists_also_fire}, got {list_fired}:\n{text}"
        );
    }

    // 3a. Copy of the real driver -> fails identity (different real path).
    {
        let vf = Fixture::empty("wp257-v257r-copy");
        let bin = vf.path("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let real_target = std::fs::canonicalize(&real).unwrap();
        std::fs::copy(&real_target, bin.join("clang++-19")).unwrap();
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &bin);
        let (ok, text) = run_real_preflight(&env);
        assert!(!ok, "copy of real driver must fail preflight:\n{text}");
        assert!(
            text.contains("is not the clang++ of Kiln's selected LLVM"),
            "copy must fail identity:\n{text}"
        );
    }

    // 3b. Hard link on same filesystem (using FakeHost so link is always same-fs) -> fails identity.
    {
        let host = FakeHost::complete("wp257-v257r-hardlink");
        let hl_dir = host.f.path("hl_bin");
        std::fs::create_dir_all(&hl_dir).unwrap();
        std::fs::hard_link(&host.clangxx_path, hl_dir.join("clang++-19")).unwrap();
        let mut env = host.step_env();
        prepend_gate_path(&mut env, &hl_dir);
        let info = ci::probe_host_with_cargo(host.f.root(), host.fake_cargo.as_os_str(), &env);
        let failures = ci::check_preflight(&info, &env);
        assert!(
            failures.iter().any(|m| m.contains("is not the clang++ of Kiln's selected LLVM")),
            "hard link to driver in another dir must fail identity: {failures:?}"
        );
    }

    // 3c. Symlink to another program (`/usr/bin/true`) -> fails preflight (missing / broken probe).
    {
        let vf = Fixture::empty("wp257-v257r-other-prog");
        let bin = vf.path("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let other = write_script(
            &vf,
            "other_prog",
            "printf 'Debian clang version 19.1.7 (other)\\n' >&2\nexit 0\n",
        );
        std::os::unix::fs::symlink(&other, bin.join("clang++-19")).unwrap();
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &bin);
        let (ok, text) = run_real_preflight(&env);
        assert!(!ok, "symlink to another program must fail preflight:\n{text}");
        assert!(text.contains("is not the clang++ of Kiln's selected LLVM"), "{text}");
    }

    // 3d. Symlink to the REAL driver in another directory -> PASSES preflight with unchanged verdicts!
    //     (Fresh directory `sym_bin`, NEVER opened for writing — §0 hygiene!)
    {
        let vf = Fixture::empty("wp257-v257r-real-symlink");
        let sym_bin = vf.path("sym_bin");
        std::fs::create_dir_all(&sym_bin).unwrap();
        let sym_pp = sym_bin.join("clang++-19");
        std::os::unix::fs::symlink(&real, &sym_pp).unwrap();
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &sym_bin);
        let (ok, text) = run_real_preflight(&env);
        assert!(ok, "symlink to real driver in another dir must PASS preflight:\n{text}");
        // Unchanged verdicts through `clang_command`:
        let tmp = vf.path("tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        vf.write("ok.cpp", "#include <stddef.h>\nint x = sizeof(size_t);\n");
        vf.write("bad.cpp", "int x = \"bad\";\n");
        assert!(
            xtask::transform::oracles::clang_command(&sym_pp, &["ok.cpp"], vf.root(), &tmp, None)
                .output()
                .unwrap()
                .status
                .success()
        );
        assert!(
            !xtask::transform::oracles::clang_command(&sym_pp, &["bad.cpp"], vf.root(), &tmp, None)
                .output()
                .unwrap()
                .status
                .success()
        );
    }

    // 4a. Kiln's side: `KILN_RESOURCE_DIR` empty dir -> `slip toolchain --json` fails closed;
    //     `predefines`-only dir (no `include/` or `include-clang22/`) -> empty builtin run!
    {
        let real_env = real_host_step_env();
        let cargo = real_env.cargo();
        let empty_res = f.path("empty_kiln_res");
        std::fs::create_dir_all(&empty_res).unwrap();
        let out_empty = test_runner::command_with_env(&cargo, &real_env.gate_env)
            .env("KILN_RESOURCE_DIR", &empty_res)
            .args([
                "run",
                "--quiet",
                "--package",
                "slip_cli",
                "--bin",
                "slip",
                "--",
                "toolchain",
                "--json",
            ])
            .current_dir(repo_root())
            .output()
            .unwrap();
        assert!(
            !out_empty.status.success(),
            "empty KILN_RESOURCE_DIR (missing predefines) must fail closed: {out_empty:?}"
        );

        let predef_only = f.path("predef_only_res");
        std::fs::create_dir_all(&predef_only).unwrap();
        std::os::unix::fs::symlink(
            real_tc.resource_dir.join("predefines"),
            predef_only.join("predefines"),
        )
        .unwrap();
        let out_predef = test_runner::command_with_env(&cargo, &real_env.gate_env)
            .env("KILN_RESOURCE_DIR", &predef_only)
            .args([
                "run",
                "--quiet",
                "--package",
                "slip_cli",
                "--bin",
                "slip",
                "--",
                "toolchain",
                "--json",
            ])
            .current_dir(repo_root())
            .output()
            .unwrap();
        assert!(out_predef.status.success(), "predefines-only resource dir runs: {out_predef:?}");
        let tc_predef = ci::parse_kiln_toolchain_json(&out_predef.stdout).expect("parse JSON");
        assert_eq!(
            tc_predef.search[0].angled, tc_predef.search[1].angled,
            "predefines-only KILN_RESOURCE_DIR must report empty builtin run: {:?}",
            tc_predef.search
        );
    }

    // 4b. Kiln's side: fake LLVM 19 prefix whose `bin/clang++` symlinks to the
    //     real driver (`host_kiln_clangxx()`):
    //     - with a DIFFERENT `include/c++/v1`: identity PASSES, list comparison FAILS!
    //     - with `include` symlinked to the real LLVM 19's `include`: preflight PASSES!
    for (tag, link_real_include) in [("alt-libcxx", false), ("real-libcxx-link", true)] {
        let vf = Fixture::empty(&format!("wp257-v257r-kiln-llvm19-{tag}"));
        let prefix = vf.path("llvm19");
        std::fs::create_dir_all(prefix.join("bin")).unwrap();
        std::fs::create_dir_all(prefix.join("lib/clang/19")).unwrap();
        if link_real_include {
            std::os::unix::fs::symlink(real_llvm.join("include"), prefix.join("include")).unwrap();
        } else {
            std::fs::create_dir_all(prefix.join("include/c++/v1")).unwrap();
            std::fs::write(prefix.join("include/c++/v1/ranges"), "// fake\n").unwrap();
        }
        let prefix = prefix.canonicalize().unwrap();
        for tool in ["opt", "llc"] {
            let _ = write_script(&vf, &format!("llvm19/bin/{tool}"), "exit 0\n");
        }
        // Symlink `bin/clang++` to real driver (fresh path, never written through!).
        std::os::unix::fs::symlink(&real, prefix.join("bin/clang++")).unwrap();
        let _ = write_script(
            &vf,
            "llvm19/bin/llvm-config",
            &format!(
                "case \"$1\" in --version) echo 19.1.7;; --prefix) echo '{}';; *) exit 0;; esac\n",
                prefix.display()
            ),
        );
        let mut env = real_host_step_env();
        prepend_gate_path(&mut env, &prefix.join("bin"));
        let (ok, text) = run_real_preflight(&env);
        if link_real_include {
            assert!(
                ok,
                "{tag}: fake LLVM 19 linking real clang++ & real include must PASS:\n{text}"
            );
        } else {
            assert!(!ok, "{tag}: different include/c++/v1 must FAIL list comparison:\n{text}");
            assert!(
                !text.contains("is not the clang++ of Kiln's selected LLVM")
                    && text.contains("Kiln -stdlib=libc++ search list"),
                "{tag}: identity must PASS and -stdlib=libc++ list comparison must FAIL:\n{text}"
            );
        }
    }
}

include!("zz_review275r3_ci.rs");
include!("zz_review275r4_ci.rs");
