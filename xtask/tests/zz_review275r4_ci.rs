// WP-275 re-check 4 probes (not for merge). Each one is a permanent test
// once its finding is fixed: the gate's `test` step must build and run
// with debug assertions and overflow checks on, whatever the source.

fn zz_r4_fixture(f: &Fixture) {
    write_profile_precedence_fixture(f, true);
    // A doctest whose own code checks the settings rustdoc compiled it with.
    f.write("profile_fixture/src/lib.rs", r#"
/// ```
/// assert!(cfg!(debug_assertions), "doctest compiled without debug assertions");
/// let x: u8 = std::hint::black_box(255);
/// assert!(std::panic::catch_unwind(|| x + 1).is_err(), "doctest wrapped on overflow");
/// profile_fixture::assert_profile();
/// ```
pub fn assert_profile() {
    let overflow_checks = std::panic::catch_unwind(|| std::hint::black_box(u8::MAX) + 1).is_err();
    let actual = (cfg!(debug_assertions), overflow_checks, cfg!(panic = "unwind"));
    assert_eq!(actual, (true, true, true), "unexpected compilation profile");
}

#[test]
fn test_profile_is_pinned() { assert_profile(); }
"#);
}

/// Runs the gate's `test` step on the fixture under `files` (path, text) and
/// `vars`; returns (ok, output).
fn zz_r4_gate_test_step(name: &str, files: &[(&str, &str)], vars: &[(&str, &str)]) -> (bool, String) {
    let f = Fixture::empty(name);
    let manifest = "[workspace]\nmembers = [\"xtask\", \"profile_fixture\"]\ndefault-members = [\"profile_fixture\"]\nresolver = \"3\"\n";
    zz_r4_fixture(&f);
    f.write("Cargo.toml", manifest);
    let cargo = ci::cargo();
    let mut env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    for n in ["HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN", "RUSTC"] {
        if let Some(value) = std::env::var_os(n) {
            env.set_gate_var(n, value);
        }
    }
    env.set_gate_var("CARGO_HOME", f.path("cargo-home"));
    f.write("cargo-home/config.toml", "");
    for (path, text) in files {
        if *path == "Cargo.toml" {
            f.write(path, &format!("{manifest}\n{text}"));
        } else {
            f.write(path, text);
        }
    }
    for (k, v) in vars {
        env.set_gate_var(*k, *v);
    }
    env.test_root = Some(f.path("scratch"));
    std::fs::create_dir_all(f.path("scratch")).unwrap();
    env.probe_runner = Some(PathBuf::from(env!("CARGO_BIN_EXE_xtask")));
    let opts = Options { steps: vec!["test"], ..Options::default() };
    let mut out = Vec::new();
    let ok =
        ci::run(&opts, f.root(), &cargo, Path::new(env!("CARGO_BIN_EXE_xtask")), &env, &mut out);
    (ok, String::from_utf8_lossy(&out).into_owned())
}

const ZZ_R4_PKG: &str =
    "debug-assertions = false\noverflow-checks = false\nopt-level = 3\n";

/// Control: the fixture passes the gate with no override.
#[test]
fn zz_r4_control_fixture_passes_the_gate() {
    let (ok, text) = zz_r4_gate_test_step("zz-r4-control", &[], &[]);
    assert!(ok && text.contains("ci: ok"), "{text}");
}

/// A per-package profile override beats `--config profile.dev.*`.
#[test]
fn zz_r4_gate_pins_the_profile_against_package_overrides() {
    let mut failed = Vec::new();
    for (source, profile) in [
        ("Cargo.toml", "dev"),
        ("Cargo.toml", "test"),
        (".cargo/config.toml", "dev"),
        ("cargo-home/config.toml", "dev"),
    ] {
        let text = format!("[profile.{profile}.package.profile_fixture]\n{ZZ_R4_PKG}");
        let name = format!("zz-r4-pkg-{}-{profile}", source.replace(['/', '.'], "-"));
        let (ok, out) = zz_r4_gate_test_step(&name, &[(source, &text)], &[]);
        if !ok {
            let why: Vec<_> =
                out.lines().filter(|l| l.contains("unexpected compilation profile") || l.contains("panicked")).take(2).collect();
            failed.push(format!("{source} [profile.{profile}.package.*]: {why:?}"));
        }
    }
    assert!(failed.is_empty(), "the gate's build took the override:\n{}", failed.join("\n"));
}

/// Config-file rustflags / rustdocflags are neither refused nor overridden
/// when the caller's environment has no RUSTFLAGS / RUSTDOCFLAGS.
#[test]
fn zz_r4_gate_ignores_config_file_rust_flags() {
    let mut failed = Vec::new();
    for (source, text) in [
        (".cargo/config.toml", "[build]\nrustflags = [\"-O\"]\n"),
        ("cargo-home/config.toml", "[build]\nrustflags = [\"-O\"]\n"),
        (".cargo/config.toml", "[target.'cfg(all())']\nrustflags = [\"-C\", \"debug-assertions=off\"]\n"),
        (".cargo/config.toml", "[build]\nrustdocflags = [\"-C\", \"opt-level=3\"]\n"),
        ("cargo-home/config.toml", "[build]\nrustdocflags = [\"-C\", \"debug-assertions=off\"]\n"),
    ] {
        let name = format!("zz-r4-flags-{}", failed.len());
        let (ok, out) = zz_r4_gate_test_step(&name, &[(source, text)], &[]);
        if !ok {
            let why: Vec<_> = out
                .lines()
                .filter(|l| l.contains("debug assertions") || l.contains("wrapped") || l.contains("unexpected compilation profile"))
                .take(2)
                .collect();
            failed.push(format!("{source} {text:?}: {why:?}"));
        }
    }
    assert!(failed.is_empty(), "the gate's build took the flags:\n{}", failed.join("\n"));
}
