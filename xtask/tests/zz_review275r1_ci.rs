// Review probes for WP-275 fix round 1, included at the end of
// xtask/tests/ci.rs (they use its FakeEnv). Not for landing as is.

/// SF-3 end to end: `xtask ci --step test` with `SLIP_TEST_RSS_CAP_KB` in
/// the caller's environment kills a test binary over the cap, and says it
/// was the gate's cap. The head's cap test drives `test_runner` directly,
/// so nothing pins that the step passes the variable on (mutant N3). No
/// cargo runner here, as on a hosted runner (capped-run.sh would fire too).
#[test]
fn zz_r1_the_test_step_applies_the_rss_cap_from_the_environment() {
    let env = FakeEnv::new(
        "zz-r1-cap-e2e",
        &[("grow", "python3 -I -c 'import time; b = b\"x\" * (256 << 20); time.sleep(30)'")],
    );
    let mut cmd = env.xtask_cmd(&["--step", "test"], "");
    for (k, _) in std::env::vars_os() {
        if k.to_str().is_some_and(|k| k.starts_with("CARGO_TARGET_") && k.ends_with("_RUNNER")) {
            cmd.env_remove(&k);
        }
    }
    let started = std::time::Instant::now();
    let out = cmd.env("SLIP_TEST_RSS_CAP_KB", "65536").output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(started.elapsed() < std::time::Duration::from_secs(25), "not killed: {stdout}");
    assert!(stdout.contains("over SLIP_TEST_RSS_CAP_KB=65536"), "{stdout}");
    assert!(stdout.contains("killed: it and its children held"), "{stdout}");
}

/// Q4: a caller's `CARGO_PROFILE_DEV_DEBUG` / `CARGO_INCREMENTAL` pass
/// through to every cargo the gate starts (the gate's defaults apply only
/// when unset; mutant N5 makes the defaults win).
#[test]
fn zz_r1_a_callers_build_settings_pass_through() {
    let env = FakeEnv::new("zz-r1-defaults-pass", &[("alpha", "echo ok")]);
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
    let out = env
        .xtask_cmd(&["--step", "clippy", "--step", "test"], "")
        .env("CARGO", &cargo)
        .env("CARGO_PROFILE_DEV_DEBUG", "1")
        .env("CARGO_INCREMENTAL", "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let logged = std::fs::read_to_string(&seen).unwrap_or_default();
    assert!(logged.lines().count() >= 2, "{logged}");
    for line in logged.lines() {
        assert!(line.ends_with(" DEV_DEBUG=1 INCREMENTAL=1"), "{line}");
    }
}
