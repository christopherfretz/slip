//! Re-check 2 of WP-283 (S6): the gate passes the caller's `RUSTFLAGS` to
//! its `clippy` and `kiln` steps, and preflight refuses only codegen
//! switches. A lint-level switch turns the process rule off (shown with a
//! real Clippy in `.build/review-283/r2/`); preflight should refuse it.
use std::ffi::OsString;
use xtask::ci;

#[test]
fn zz_review283r2_preflight_refuses_switching_the_process_rule_off() {
    let host = ci::HostInfo::default();
    let mut missed = Vec::new();
    for (name, value) in [
        ("RUSTFLAGS", "-A clippy::disallowed_methods"),
        ("RUSTFLAGS", "-Aclippy::disallowed_methods"),
        ("RUSTFLAGS", "--cap-lints=warn"),
        ("RUSTFLAGS", "--cap-lints allow"),
        ("CARGO_BUILD_RUSTFLAGS", "-A clippy::style"),
        ("CARGO_ENCODED_RUSTFLAGS", "-A\x1fclippy::disallowed_methods"),
    ] {
        let env = ci::StepEnv {
            gate_env: vec![(OsString::from(name), OsString::from(value))],
            ..ci::StepEnv::default()
        };
        let refused = ci::check_preflight(&host, &env)
            .into_iter()
            .any(|m| m.starts_with(&format!("preflight: {name} ")));
        if !refused {
            missed.push(format!("{name}={value:?}"));
        }
    }
    assert!(missed.is_empty(), "preflight accepted: {missed:?}");
}
