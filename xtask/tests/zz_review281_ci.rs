// WP-281 review probes (not for merge). Each asserts the behaviour a fix
// should give, so it fails on the head; the `zz281_demo_*` ones pass and
// show that a gap is reachable with a real Cargo.

/// The eight `--config` pins `gate_cargo_args` adds to a compiling command.
fn zz281_pins() -> Vec<String> {
    let mut pins = Vec::new();
    for profile in ["dev", "test"] {
        for (key, value) in [
            ("debug-assertions", "true"),
            ("overflow-checks", "true"),
            ("opt-level", "0"),
            ("panic", "\"unwind\""),
        ] {
            pins.push("--config".to_owned());
            pins.push(format!("profile.{profile}.{key}={value}"));
        }
    }
    pins
}

/// The `profile` object Cargo reports for `package`'s `lib` artifact when
/// `args` (plus the gate's pins and `--message-format=json`) runs in `root`.
fn zz281_reported_lib_profile(root: &Path, args: &[&str], package: &str) -> String {
    let vars = ["PATH", "HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN", "RUSTC"]
        .into_iter()
        .filter_map(|name| std::env::var_os(name).map(|value| (name.into(), value)))
        .chain([("CARGO_HOME".into(), root.join("cargo-home").into_os_string())]);
    let env = ci::StepEnv::from_vars(vars, None, 4);
    let out = test_runner::command_with_env(&ci::cargo(), &env.gate_env)
        .args(args)
        .args(zz281_pins())
        .arg("--message-format=json")
        .current_dir(root)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8(out.stdout).unwrap();
    let mut found = Vec::new();
    for line in stdout.lines() {
        let Ok(v) = slip_model::json::parse(line.as_bytes()) else { continue };
        let is_lib = v
            .get("target")
            .and_then(|t| t.get("kind"))
            .and_then(slip_model::json::Value::as_array)
            .is_some_and(|k| k.iter().any(|k| k.as_str() == Some("lib")));
        let name = v.get("target").and_then(|t| t.get("name")).and_then(|n| n.as_str());
        if v.get("reason").and_then(|r| r.as_str()) == Some("compiler-artifact")
            && is_lib
            && name == Some(package)
        {
            let p = v.get("profile").unwrap();
            found.push(format!(
                "debug_assertions={:?} overflow_checks={:?} test={:?}",
                p.get("debug_assertions"),
                p.get("overflow_checks"),
                p.get("test")
            ));
        }
    }
    found.join(" | ")
}

/// MF-1 reachability: a `dev`-only per-package override, restored for
/// `test`, passes the `test` step's profile check while the dev-profile
/// build (`cargo build -p slip_cli`, the gate's `slip` for `transform`)
/// takes it.
#[test]
fn zz281_demo_dev_only_package_override_escapes_the_test_step() {
    let fixture = wp281_profile_fixture("zz281-split");
    let text = "[profile.dev.package.profile_fixture]\noverflow-checks = false\ndebug-assertions = false\n\
                [profile.test.package.profile_fixture]\noverflow-checks = true\ndebug-assertions = true\n";
    let (ok, out) = wp281_run_fixture(&fixture, "Cargo.toml", text);
    let build = zz281_reported_lib_profile(
        fixture.root(),
        &["build", "--offline", "-p", "profile_fixture"],
        "profile_fixture",
    );
    let test = zz281_reported_lib_profile(
        fixture.root(),
        &["test", "--offline", "--no-run", "-p", "profile_fixture"],
        "profile_fixture",
    );
    eprintln!("gate test step ok={ok}\nbuild: {build}\ntest --no-run: {test}");
    assert!(ok && out.contains("ci: ok"), "{out}");
    assert!(build.contains("debug_assertions=Some(Bool(false))"), "{build}");
    assert!(build.contains("overflow_checks=Some(Bool(false))"), "{build}");
}

/// MF-1: the gate's build of `slip` (dev profile) is never checked. The
/// stream Cargo gives for a `slip` built without overflow checks must not
/// yield the executable `transform --slip` then runs.
#[test]
fn zz281_slip_build_refuses_an_unpinned_profile() {
    let stream = concat!(
        r#"{"reason":"compiler-artifact","package_id":"path+file:///fake/crates/slip_cli#0.0.0","manifest_path":"/fake/crates/slip_cli/Cargo.toml","target":{"kind":["bin"],"name":"slip","src_path":"/fake/crates/slip_cli/src/main.rs"},"profile":{"test":false,"debug_assertions":false,"overflow_checks":false,"opt_level":"0"},"executable":"/fake/slip","fresh":true}"#,
        "\n",
        r#"{"reason":"build-finished","success":true}"#,
        "\n"
    );
    let got = xtask::transform::slip_from_cargo_messages(stream);
    assert!(got.is_err(), "the gate's slip build took an unpinned profile: {got:?}");
}

/// SF-1: a non-workspace (path or registry) dependency such as Kiln is
/// not checked. `[profile.dev.package."*"] overflow-checks = false` turns
/// a test that must fail (an overflow in the dependency) into a pass.
#[test]
fn zz281_dependency_overflow_checks_are_pinned() {
    let f = Fixture::empty("zz281-dep");
    write_profile_precedence_fixture(&f, false);
    f.write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"xtask\", \"profile_fixture\"]\nexclude = [\"dep\"]\n\
         default-members = [\"profile_fixture\"]\nresolver = \"3\"\n\n\
         [profile.dev.package.\"*\"]\noverflow-checks = false\ndebug-assertions = false\n",
    );
    f.write("dep/Cargo.toml", "[package]\nname = \"dep\"\nversion = \"0.0.0\"\nedition = \"2024\"\n");
    f.write(
        "dep/src/lib.rs",
        "pub fn next(x: u8) -> u8 { x + 1 }\npub fn checked() -> bool { cfg!(debug_assertions) }\n",
    );
    f.write(
        "profile_fixture/Cargo.toml",
        "[package]\nname = \"profile_fixture\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
         [dependencies]\ndep = { path = \"../dep\" }\n",
    );
    f.write(
        "profile_fixture/src/lib.rs",
        "#[test]\nfn wraps() { assert_eq!(dep::next(std::hint::black_box(255)), 0); }\n",
    );
    f.write("cargo-home/config.toml", "");
    std::fs::create_dir_all(f.path("scratch")).unwrap();
    let vars = ["PATH", "HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN", "RUSTC"]
        .into_iter()
        .filter_map(|name| std::env::var_os(name).map(|value| (name.into(), value)))
        .chain([("CARGO_HOME".into(), f.path("cargo-home").into_os_string())]);
    let mut env = ci::StepEnv::from_vars(vars, None, 4);
    env.test_root = Some(f.path("scratch"));
    env.probe_runner = Some(PathBuf::from(env!("CARGO_BIN_EXE_xtask")));
    let opts = Options { steps: vec!["test"], ..Options::default() };
    let mut out = Vec::new();
    let ok =
        ci::run(&opts, f.root(), &ci::cargo(), Path::new(env!("CARGO_BIN_EXE_xtask")), &env, &mut out);
    let out = String::from_utf8(out).unwrap();
    assert!(!ok, "the gate passed a test that holds only without the dependency's overflow checks:\n{out}");
}

/// N-1 (g): `[profile.dev.build-override] opt-level = 3`, a common
/// `$CARGO_HOME` speed setting that changes no test's verdict, makes the
/// gate refuse the workspace build script.
#[test]
fn zz281_build_override_opt_level_is_not_refused() {
    let fixture = wp281_profile_fixture("zz281-build-override");
    let (ok, out) = wp281_run_fixture(
        &fixture,
        "cargo-home/config.toml",
        "[profile.dev.build-override]\nopt-level = 3\n",
    );
    assert!(ok && out.contains("ci: ok"), "{out}");
}

/// Override hunt: `[target.<triple>] rustflags` and `[build] rustflags`
/// with RUSTFLAGS absent are shadowed (the gate passes), as is a
/// caller-free `CARGO_BUILD_RUSTFLAGS`-free run.
#[test]
fn zz281_target_triple_rustflags_are_shadowed() {
    let fixture = wp281_profile_fixture("zz281-triple");
    let triple = String::from_utf8(
        Command::new("rustc").args(["--print", "host-tuple"]).output().unwrap().stdout,
    )
    .unwrap();
    let text = format!("[target.{}]\nrustflags = [\"-C\", \"overflow-checks=off\"]\n", triple.trim());
    let (ok, out) = wp281_run_fixture(&fixture, "cargo-home/config.toml", &text);
    assert!(ok && out.contains("ci: ok"), "{out}");
}

/// SF-3: the `kiln` step's profile check (spec §2: "The `test` and `kiln`
/// steps require ...") has no test; gating the check on `step_name ==
/// "test"` survives the whole `ci` binary. The crates that link Kiln are
/// built only by this step.
#[test]
fn zz281_kiln_step_checks_workspace_profiles() {
    let fixture = FakeEnv::new("zz281-kiln-profile", &[("alpha", "echo alpha-ok")]);
    let existing = std::fs::read_to_string(&fixture.kiln_json).unwrap();
    let library = r#"{"reason":"compiler-artifact","package_id":"path+file:///fake/crates/slip_kiln#0.0.0","manifest_path":"/fake/crates/slip_kiln/Cargo.toml","target":{"kind":["lib"],"name":"slip_kiln"},"profile":{"test":false,"debug_assertions":true,"overflow_checks":false,"opt_level":"0"},"executable":null}"#;
    std::fs::write(&fixture.kiln_json, format!("{library}\n{existing}")).unwrap();
    let opts = Options { steps: vec!["kiln"], ..Options::default() };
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
    assert!(
        !ok && out.contains("workspace crate `slip_kiln` artifact `slip_kiln`")
            && out.contains("overflow_checks=true"),
        "{out}"
    );
}
