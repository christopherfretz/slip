// Re-check 3 of WP-275 fix round 3 (reviewer probes; included from ci.rs).

/// FAILS on e04574564. `-O` is rustc's `-C opt-level=3`: with cargo's dev
/// profile (opt-level 0, so cargo passes no `-C debug-assertions`), it turns
/// debug assertions and overflow checks off (checked: `RUSTFLAGS=-O cargo
/// run` prints `cfg!(debug_assertions) == false` and wraps on overflow).
/// The refusal covers `-C opt-level=N` but not its short form.
#[test]
fn zz_r3_preflight_refuses_the_short_optimisation_flag() {
    let host = ci::HostInfo::default();
    for (name, sep) in [
        ("RUSTFLAGS", " "),
        ("CARGO_ENCODED_RUSTFLAGS", "\x1f"),
        ("CARGO_BUILD_RUSTFLAGS", " "),
        ("CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS", " "),
    ] {
        let args = ["-C", "link-arg=-fuse-ld=lld", "-O"];
        let env = ci::StepEnv {
            gate_env: vec![(OsString::from(name), OsString::from(args.join(sep)))],
            ..ci::StepEnv::default()
        };
        let refused: Vec<String> = ci::check_preflight(&host, &env)
            .into_iter()
            .filter(|m| m.starts_with(&format!("preflight: {name} ")))
            .collect();
        assert_eq!(refused.len(), 1, "{name}={args:?} not refused");
    }
}

/// FAILS on e04574564 (FU). Doc tests are part of the `test` step and
/// rustdoc compiles them with `RUSTDOCFLAGS`: `-C opt-level=3` there turns
/// their debug assertions off, the same class as RUSTFLAGS.
#[test]
fn zz_r3_preflight_refuses_verdict_flags_in_rustdocflags() {
    let host = ci::HostInfo::default();
    for name in ["RUSTDOCFLAGS", "CARGO_BUILD_RUSTDOCFLAGS"] {
        let env = ci::StepEnv {
            gate_env: vec![(OsString::from(name), OsString::from("-C opt-level=3"))],
            ..ci::StepEnv::default()
        };
        let refused: Vec<String> = ci::check_preflight(&host, &env)
            .into_iter()
            .filter(|m| m.contains(name))
            .collect();
        assert_eq!(refused.len(), 1, "{name} not refused");
    }
}

/// Passes on e04574564; kills re-check 2's PRE-ownstatus as it was defined
/// (`own_status: Some("VmRSS: 1 kB".into())`), which
/// `wp275_probe_host_supplies_its_own_vmrss` lets through: a constant has a
/// `VmRSS:` line too. The probe's status is this process's own.
#[cfg(target_os = "linux")]
#[test]
fn zz_r3_probe_host_reads_this_process_status() {
    let fixture = Fixture::empty("zz-r3-own-status");
    let host = ci::probe_host(fixture.root(), &ci::StepEnv::default());
    let status = host.own_status.as_deref().expect("Linux /proc/self/status");
    let pid = format!("Pid:\t{}", std::process::id());
    assert!(status.lines().any(|l| l == pid), "not this process's status:\n{status}");
    assert!(status.lines().any(|l| l.starts_with("VmRSS:")), "{status}");
}
