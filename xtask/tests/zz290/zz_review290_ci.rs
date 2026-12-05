// WP-290 review probes (not for merge). A failure on the head is a finding
// unless the probe is marked "expected".

/// The WP-290 N-A fixture, factored: a test-profile (checked) `xtask` sits at
/// the public dev path; the dev profile turns the checks off.
fn zz290_fixture(name: &str, build_env: &[(&str, &str)], target_sub: &str) -> (Fixture, PathBuf) {
    let fixture = wp281_profile_fixture(name);
    let workspace = "[workspace]\nmembers = [\"xtask\", \"profile_fixture\", \"slip_cli\"]\n\
default-members = [\"profile_fixture\"]\nresolver = \"3\"\n";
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
        "fn main() {\n    assert!(std::env::args().skip(1).eq([\"toolchain\", \"--json\"]));\n    print!(\"{}\", include_str!(\"../toolchain.json\"));\n}\n",
    );
    fixture.write("tests/transform/rename/one/test.txt", "spec: edits §9\n");
    fixture.write("xtask/oracle.txt", &host_clang_oracle_line());
    fixture.write(
        "xtask/src/main.rs",
        r#"fn main() {
    use std::io::Write;
    use std::os::unix::ffi::OsStrExt;
    let mut args = std::env::args().skip(1);
    let verb = args.next().unwrap();
    if matches!(verb.as_str(), "witness" | "transform") {
        std::panic::set_hook(Box::new(|_| {}));
        let overflow = std::panic::catch_unwind(|| std::hint::black_box(u8::MAX) + 1).is_err();
        println!("debug_assertions={} overflow_checks={overflow}", cfg!(debug_assertions));
        if verb == "transform" {
            println!("re-entered: {} from {}", args.next().unwrap(), std::env::current_exe().unwrap().display());
            println!("{}", include_str!("../oracle.txt").trim());
        }
        return;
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
    let built = Command::new(ci::cargo())
        .args(["build", "--profile", "test", "-p", "xtask"])
        .env_clear()
        .envs(wp281_fixture_vars(&fixture))
        .envs(build_env.iter().map(|(k, v)| (OsString::from(k), OsString::from(v))))
        .current_dir(fixture.root())
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let parent = fixture.path(&format!("target/{target_sub}debug/xtask"));
    (fixture, parent)
}

fn zz290_witness(parent: &Path) -> String {
    let out = Command::new(parent).arg("witness").output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn zz290_gate(
    fixture: &Fixture,
    steps: Vec<&'static str>,
    xtask: &Path,
    extra: &[(&str, &str)],
    test_root: bool,
) -> (bool, String) {
    let vars = wp281_fixture_vars(fixture)
        .chain(extra.iter().map(|(k, v)| (OsString::from(k), OsString::from(v))));
    let mut env = ci::StepEnv::from_vars(vars, None, 4);
    env.test_root = test_root.then(|| fixture.path("scratch"));
    env.probe_runner = Some(PathBuf::from(env!("CARGO_BIN_EXE_xtask")));
    let opts = Options { steps, ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(&opts, fixture.root(), &ci::cargo(), xtask, &env, &mut out);
    (ok, String::from_utf8(out).unwrap())
}

const ZZ290_PINNED: &str = "debug_assertions=true overflow_checks=true";

/// Each re-entry step alone (the combined case is the permanent test).
#[test]
fn zz290_each_reentry_step_alone_runs_the_checked_copy() {
    for step in ["transform", "clang-lint"] {
        let (fixture, parent) = zz290_fixture(&format!("zz290-alone-{step}"), &[], "");
        let (ok, out) = zz290_gate(&fixture, vec![step], &parent, &[], true);
        assert_ne!(zz290_witness(&parent), ZZ290_PINNED, "{step}: probe did not replace");
        assert!(ok && out.contains(&format!("{ZZ290_PINNED}\nre-entered: ")), "{step}: {out}");
        assert!(out.contains("/xtask-ci-out-"), "{step}: re-entry not from scratch: {out}");
    }
}

/// `CARGO_BUILD_TARGET`: the public path is `target/<triple>/debug/xtask`.
#[test]
fn zz290_build_target_triple_subdir() {
    let triple = host_target_triple();
    let sub = format!("{triple}/");
    let (fixture, parent) =
        zz290_fixture("zz290-triple", &[("CARGO_BUILD_TARGET", triple.as_str())], &sub);
    assert_eq!(zz290_witness(&parent), ZZ290_PINNED);
    let (ok, out) = zz290_gate(
        &fixture,
        vec!["transform", "clang-lint"],
        &parent,
        &[("CARGO_BUILD_TARGET", triple.as_str())],
        true,
    );
    eprintln!("public after gate: {}", zz290_witness(&parent));
    assert!(ok, "{out}");
    for mode in ["--slip", "--clang-lint"] {
        assert!(out.contains(&format!("{ZZ290_PINNED}\nre-entered: {mode}")), "{out}");
    }
}

/// A symlinked target directory: the parent path goes through the link.
#[test]
fn zz290_symlinked_target_dir() {
    let (fixture, _) = zz290_fixture("zz290-symlink", &[], "");
    std::os::unix::fs::symlink(fixture.path("target"), fixture.path("tlink")).unwrap();
    let parent = fixture.path("tlink/debug/xtask");
    let (ok, out) = zz290_gate(&fixture, vec!["transform", "clang-lint"], &parent, &[], true);
    assert!(ok, "{out}");
    for mode in ["--slip", "--clang-lint"] {
        assert!(out.contains(&format!("{ZZ290_PINNED}\nre-entered: {mode}")), "{out}");
    }
}

/// Class: a guard wider/narrower than its sibling. With no SLIP_TEST_ROOT and
/// no CARGO_TARGET_DIR, the `test` step's scratch base is Cargo's target
/// directory (metadata), but the re-entry copy goes to `<cwd>/target`: from a
/// subdirectory (or with `build.target-dir` configured) that is a stray
/// directory in the source tree, left behind after the run.
#[test]
fn zz290_reentry_scratch_follows_the_target_dir_without_test_root() {
    let (fixture, parent) = zz290_fixture("zz290-noroot", &[], "");
    let stray = std::env::current_dir().unwrap().join("target");
    let existed = stray.exists();
    let (ok, out) = zz290_gate(&fixture, vec!["clang-lint"], &parent, &[], false);
    eprintln!("OUT:\n{out}\nexisted={existed}");
    let created = !existed && stray.exists();
    if created {
        let _ = std::fs::remove_dir(&stray);
    }
    assert!(ok, "{out}");
    assert!(!created, "re-entry scratch created a stray `{}`:\n{out}", stray.display());
}

/// Expected to fail on the head: the r2 probe's literal assertion (the public
/// path is not replaced) is superseded by the copy; recorded for the report.
#[test]
fn zz290_expected_r2_literal_public_path_unchanged() {
    let (fixture, parent) = zz290_fixture("zz290-r2literal", &[], "");
    let _ = zz290_gate(&fixture, vec!["fmt"], &parent, &[], true);
    assert_eq!(zz290_witness(&parent), ZZ290_PINNED);
}

/// Class: a self-check clause no test fails without. spec/harness.md §2
/// "Failure to preserve it fails the gate with `ci: FAILED (xtask-reentry)`":
/// the existing missing-executable case asserts only "cannot run ", which the
/// fall-through (no snapshot, empty path) also prints. Kills
/// R290-ReentryFailFallsThrough.
#[test]
fn zz290_reentry_preservation_failure_is_the_named_refusal() {
    let fixture = Fixture::empty("zz290-reentry-fail");
    std::fs::create_dir_all(fixture.path("scratch")).unwrap();
    let mut env = ci::StepEnv::from_vars(wp281_fixture_vars(&fixture), None, 4);
    env.test_root = Some(fixture.path("scratch"));
    let opts = Options { steps: vec!["clang-lint"], ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(
        &opts,
        fixture.root(),
        &ci::cargo(),
        Path::new("/nonexistent/replaced-xtask"),
        &env,
        &mut out,
    );
    let out = String::from_utf8(out).unwrap();
    assert!(!ok, "{out}");
    assert!(out.contains("could not be preserved"), "{out}");
    assert!(out.ends_with("ci: FAILED (xtask-reentry)\n"), "{out}");
    assert!(!out.contains("==>"), "{out}");
}

/// Class: a self-check clause no test fails without (N-G "the refusal names
/// the remedy"): the unpinned-profile refusal's remedy text. Kills
/// R290-NoRemedyTestRunner.
#[test]
fn zz290_unpinned_profile_refusal_names_the_remedy() {
    let fixture = wp281_profile_fixture("zz290-remedy");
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
