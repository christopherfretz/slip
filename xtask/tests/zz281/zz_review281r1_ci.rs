// WP-281 FR1 re-check probes (not for merge). Each test asserts the
// behaviour the ruling asks for; a failure on the head is a finding.

/// The gate over `fixture` with `step`, the usual pass-through variables plus
/// `extra` (as a caller's environment would carry them).
fn zz281r1_run_gate(
    fixture: &Fixture,
    step: &'static str,
    xtask: &Path,
    extra: &[(&str, &str)],
) -> (bool, String) {
    let vars = ["PATH", "HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN", "RUSTC"]
        .into_iter()
        .filter_map(|name| std::env::var_os(name).map(|value| (name.into(), value)))
        .chain([("CARGO_HOME".into(), fixture.path("cargo-home").into_os_string())])
        .chain(extra.iter().map(|(k, v)| (OsString::from(k), OsString::from(v))));
    let mut env = ci::StepEnv::from_vars(vars, None, 4);
    env.test_root = Some(fixture.path("scratch"));
    env.probe_runner = Some(PathBuf::from(env!("CARGO_BIN_EXE_xtask")));
    let opts = Options { steps: vec![step], ..Options::default() };
    let mut out = Vec::new();
    let ok = ci::run(&opts, fixture.root(), &ci::cargo(), xtask, &env, &mut out);
    (ok, String::from_utf8(out).unwrap())
}

/// Class (narrower), source = environment. Cargo has no environment form
/// for `profile.<p>.package.<name>` (the variable is inert: the fixture's
/// own `assert_profile` witness passes), while `CARGO_PROFILE_<P>_BUILD_OVERRIDE_*`
/// is real: the test step refuses it even without the preflight step.
#[test]
fn zz281r1_env_package_override_is_refused_by_the_test_step() {
    let fixture = wp281_profile_fixture("zz281r1-env-pkg");
    for (var, refused) in [
        ("CARGO_PROFILE_TEST_PACKAGE_PROFILE_FIXTURE_OVERFLOW_CHECKS", false),
        ("CARGO_PROFILE_TEST_BUILD_OVERRIDE_OVERFLOW_CHECKS", true),
        ("CARGO_PROFILE_TEST_BUILD_OVERRIDE_DEBUG_ASSERTIONS", true),
        ("CARGO_PROFILE_TEST_BUILD_OVERRIDE_OPT_LEVEL", false),
    ] {
        wp281_run_fixture(&fixture, "", "");
        let value = if var.ends_with("OPT_LEVEL") { "3" } else { "false" };
        let (ok, out) = zz281r1_run_gate(
            &fixture,
            "test",
            Path::new(env!("CARGO_BIN_EXE_xtask")),
            &[(var, value)],
        );
        if refused {
            assert!(!ok && out.contains("artifact `build-script-build`"), "{var}: {out}");
        } else {
            assert!(ok && out.contains("test_profile_is_pinned ... ok"), "{var}: {out}");
        }
    }
}

/// Class (wider): settings that change no verdict pass the test step
/// together: debug info, codegen units, incremental, split debuginfo,
/// strip, optimised dependencies and an optimised build-override.
#[test]
fn zz281r1_speed_only_settings_are_not_refused() {
    let fixture = wp281_profile_fixture("zz281r1-speed");
    let text = "[profile.dev]\ndebug = 1\ncodegen-units = 4\nincremental = false\n\
                split-debuginfo = \"unpacked\"\nstrip = \"debuginfo\"\n\
                [profile.test]\ndebug = 1\ncodegen-units = 2\n\
                [profile.dev.package.\"*\"]\nopt-level = 3\ncodegen-units = 1\n\
                [profile.dev.build-override]\nopt-level = 3\ncodegen-units = 1\ndebug = 0\n";
    let (ok, out) = wp281_run_fixture(&fixture, "cargo-home/config.toml", text);
    assert!(ok && out.contains("ci: ok"), "{out}");
}

/// Class (wider), N-1's neighbour: a WORKSPACE library used only as a
/// build-dependency is a host unit Cargo builds with the build-override
/// profile. `[profile.dev.build-override] opt-level = 3` changes no test's
/// verdict (the library runs only inside the build script), yet the head
/// requires `opt_level=0` of it because its target kind is `lib`.
#[test]
fn zz281r1_build_override_on_a_workspace_build_dependency_is_not_refused() {
    let fixture = wp281_profile_fixture("zz281r1-build-dep");
    fixture.write(
        "helper/Cargo.toml",
        "[package]\nname = \"helper\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
    );
    fixture.write("helper/src/lib.rs", "pub fn level() -> &'static str { \"0\" }\n");
    fixture.write(
        "profile_fixture/Cargo.toml",
        "[package]\nname = \"profile_fixture\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
         [build-dependencies]\nhelper = { path = \"../helper\" }\n",
    );
    fixture.write(
        "profile_fixture/build.rs",
        r#"fn main() {
    let _ = helper::level();
    println!("cargo:rustc-env=PROFILE_OPT_LEVEL={}", std::env::var("OPT_LEVEL").unwrap());
}"#,
    );
    let manifest = "[workspace]\nmembers = [\"xtask\", \"profile_fixture\", \"helper\"]\n\
                    default-members = [\"profile_fixture\"]\nresolver = \"3\"\n";
    fixture.write("Cargo.toml", manifest);
    fixture.write(".cargo/config.toml", "");
    fixture.write("cargo-home/config.toml", "[profile.dev.build-override]\nopt-level = 3\n");
    let (ok, out) =
        zz281r1_run_gate(&fixture, "test", Path::new(env!("CARGO_BIN_EXE_xtask")), &[]);
    assert!(ok && out.contains("ci: ok"), "{out}");
}

/// The real `slip_cli` fixture of `wp281_gate_checks_the_real_dev_build_of_slip`
/// with an excluded path dependency `dep` and a build script. Its `slip`
/// asserts it was built with overflow checks in itself and in `dep`.
fn zz281r1_slip_fixture(name: &str) -> (Fixture, PathBuf) {
    let fixture = wp281_profile_fixture(name);
    fixture.write(
        "slip_cli/Cargo.toml",
        "[package]\nname = \"slip_cli\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
         [dependencies]\ndep = { path = \"../dep\" }\n\
         [[bin]]\nname = \"slip\"\npath = \"src/main.rs\"\n",
    );
    fixture.write("slip_cli/build.rs", "fn main() {}\n");
    fixture.write(
        "dep/Cargo.toml",
        "[package]\nname = \"dep\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
    );
    fixture.write("dep/src/lib.rs", "pub fn next(x: u8) -> u8 { x + 1 }\n");
    fixture.write("slip_cli/toolchain.json", host_slip_toolchain_json());
    fixture.write(
        "slip_cli/src/main.rs",
        r#"fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(args, ["toolchain", "--json"]);
    assert!(std::panic::catch_unwind(|| std::hint::black_box(u8::MAX) + 1).is_err(), "slip wraps");
    assert!(std::panic::catch_unwind(|| dep::next(std::hint::black_box(u8::MAX))).is_err(), "dep wraps");
    std::fs::write("slip-started", "").unwrap();
    print!("{}", include_str!("../toolchain.json"));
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
    fixture.write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"xtask\", \"slip_cli\", \"profile_fixture\"]\n\
         exclude = [\"dep\"]\ndefault-members = [\"slip_cli\", \"profile_fixture\"]\n\
         resolver = \"3\"\n",
    );
    fixture.write(".cargo/config.toml", "");
    fixture.write("cargo-home/config.toml", "");
    (fixture, transform)
}

/// MF-1 x every override source on the gate's dev build of `slip`
/// (`transform --slip` runs it): refused, shadowed, or accepted.
#[test]
fn zz281r1_slip_build_x_override_sources() {
    let (fixture, transform) = zz281r1_slip_fixture("zz281r1-slip-sources");
    let triple = String::from_utf8(
        Command::new("rustc").args(["--print", "host-tuple"]).output().unwrap().stdout,
    )
    .unwrap();
    let triple = triple.trim();
    // (case, cargo-home config, extra env, expected: Some(required) refused / None ok)
    let cases: Vec<(&str, String, Vec<(&str, &str)>, Option<&str>)> = vec![
        ("control", String::new(), vec![], None),
        (
            "\"*\" overflow off (dev), test reset",
            "[profile.dev.package.\"*\"]\noverflow-checks = false\n\
             [profile.test.package.\"*\"]\noverflow-checks = true\n"
                .into(),
            vec![],
            Some("dependency package"),
        ),
        (
            "build-override debug-assertions off",
            "[profile.dev.build-override]\ndebug-assertions = false\n".into(),
            vec![],
            Some("debug_assertions=true"),
        ),
        (
            "build-override opt-level 3",
            "[profile.dev.build-override]\nopt-level = 3\n".into(),
            vec![],
            None,
        ),
        (
            "env package override",
            String::new(),
            vec![("CARGO_PROFILE_DEV_PACKAGE_SLIP_CLI_OVERFLOW_CHECKS", "false")],
            Some("overflow_checks=true"),
        ),
        (
            "env profile-level opt-level (beaten by --config)",
            String::new(),
            vec![("CARGO_PROFILE_DEV_OPT_LEVEL", "3")],
            None,
        ),
        (
            "target rustflags shadowed",
            format!("[target.{triple}]\nrustflags = [\"-C\", \"overflow-checks=off\"]\n"),
            vec![],
            None,
        ),
        (
            "build rustflags shadowed",
            "[build]\nrustflags = [\"-C\", \"overflow-checks=off\", \"-C\", \"debug-assertions=off\"]\n"
                .into(),
            vec![],
            None,
        ),
    ];
    let mut report = Vec::new();
    for (case, config, extra, expected) in cases {
        fixture.write("cargo-home/config.toml", &config);
        let _ = std::fs::remove_file(fixture.path("slip-started"));
        let _ = std::fs::remove_file(fixture.path("transform-started"));
        let (ok, out) = zz281r1_run_gate(&fixture, "transform", &transform, &extra);
        let started = fixture.path("transform-started").exists();
        let good = match expected {
            Some(need) => !ok && out.contains(need) && !started,
            None => ok && out.contains("transform: ok") && started,
        };
        report.push(format!("{case}: ok={ok} started={started} good={good}"));
        if !good {
            report.push(out);
        }
    }
    let text = report.join("\n");
    eprintln!("{text}");
    assert!(!text.contains("good=false"), "{text}");
}

/// Class (narrower), clippy (finding SF-1): `cargo clippy --all-targets`
/// checks every target, test-mode ones included, with the `dev` profile, so
/// a dev-only per-package `debug-assertions = false` (test profile reset,
/// which the test step accepts) hides a lint in `#[cfg(debug_assertions)]`
/// code and the clippy step passes. Asserts the gate refuses it; fails on
/// the head.
#[test]
fn zz281r1_clippy_sees_debug_assertions_code_despite_a_dev_override() {
    let fixture = wp281_profile_fixture("zz281r1-clippy");
    fixture.write(
        "profile_fixture/src/extra.rs",
        "#[cfg(debug_assertions)]\npub fn hidden() -> u32 { let x: u32 = 1; x.clone() }\n",
    );
    let lib = std::fs::read_to_string(fixture.path("profile_fixture/src/lib.rs")).unwrap();
    fixture.write("profile_fixture/src/lib.rs", &format!("pub mod extra;\n{lib}"));
    let split = "[profile.dev.package.profile_fixture]\ndebug-assertions = false\n\
                 [profile.test.package.profile_fixture]\ndebug-assertions = true\n";
    for text in ["", split] {
        fixture.write("Cargo.toml", &format!("{WP281_MANIFEST}\n{text}"));
        fixture.write(".cargo/config.toml", "");
        fixture.write("cargo-home/config.toml", "");
        let (ok, out) =
            zz281r1_run_gate(&fixture, "clippy", Path::new(env!("CARGO_BIN_EXE_xtask")), &[]);
        assert!(!ok && out.contains("clippy: FAILED"), "override={}: {out}", !text.is_empty());
    }
}
