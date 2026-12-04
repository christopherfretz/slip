//! Review of WP-275 (probes; each is meant to become a permanent test in
//! `xtask/tests/ci_github.rs`). A probe that FAILS on b707b17ee is a finding.

use std::path::PathBuf;

fn repo() -> PathBuf {
    xtask::repo_root()
}

fn yml() -> String {
    std::fs::read_to_string(repo().join(".github/workflows/ci.yml")).unwrap()
}

/// SF-1 (fan-in hole): a job-level or step-level `continue-on-error`
/// turns a failed gate into `needs.<job>.result == "success"`, so `check`
/// passes. No test forbids it (mutant M-R1 survives `ci_github`).
#[test]
fn zz_no_continue_on_error_anywhere() {
    let y = yml();
    let action =
        std::fs::read_to_string(repo().join(".github/actions/slip-ci/action.yml")).unwrap();
    assert!(!y.contains("continue-on-error"), "ci.yml");
    assert!(!action.contains("continue-on-error"), "action.yml");
}

/// SF-1 (fan-in hole): a step-level `if:` on the step that runs
/// `gate-slice.sh` (other than none at all) lets the job succeed without
/// running the gate. Mutant M-R2 (`if: false` on kiln's gate step)
/// survives `ci_github`.
#[test]
fn zz_the_gate_step_is_unconditional() {
    let y = yml();
    let lines: Vec<&str> = y.lines().collect();
    for (i, l) in lines.iter().enumerate() {
        if l.contains(".github/scripts/gate-slice.sh") && !l.trim_start().starts_with('#') {
            // Walk back to the step's `- ` line; no `if:` between.
            let mut j = i;
            loop {
                let t = lines[j].trim_start();
                assert!(!t.starts_with("if:") && !t.starts_with("- if:"), "line {}: {t}", j + 1);
                if t.starts_with("- ") {
                    break;
                }
                j -= 1;
            }
        }
    }
}

/// SF-2: superseding runs on `main` are cancelled, so a merge commit
/// followed within ~21 minutes by another merge never gets a verdict
/// (its `check` reports failure from the cancelled needs). The
/// coordinator's rule is one gate per code merge on `main`.
#[test]
fn zz_main_runs_are_not_cancelled() {
    let y = yml();
    assert!(
        !y.contains("\n  cancel-in-progress: true\n"),
        "cancel-in-progress is unconditional: a push to main cancels the previous main run"
    );
}

/// SF-3 (environment parity): the runner's speed depends on these two;
/// removing either from ci.yml is not caught (mutant M-R3 survives).
#[test]
fn zz_the_workflow_pins_the_hosts_profile() {
    let y = yml();
    assert!(y.contains("CARGO_PROFILE_DEV_DEBUG: \"0\""));
    assert!(y.contains("CARGO_INCREMENTAL: \"0\""));
}

/// SF-4 (environment parity): the local gate kills a test binary over
/// `SLIP_TEST_RSS_CAP_KB` (4 GiB on the development host) through
/// `scripts/capped-run.sh`, which lives outside this repository; on the
/// runner nothing bounds a binary below the 14 GB container, so a
/// memory regression between 4 and 14 GiB is green on GitHub and red
/// locally.
#[test]
fn zz_the_runner_enforces_the_rss_cap() {
    let y = yml();
    assert!(y.contains("SLIP_TEST_RSS_CAP_KB"), "no per-binary RSS cap on the runner");
}

/// N (security hardening): the jobs never push; the checkout's token
/// need not stay in `.git/config` while untrusted PR code runs.
#[test]
fn zz_checkout_does_not_persist_the_token() {
    let y = yml();
    for (i, _) in y.match_indices("uses: actions/checkout@") {
        let rest = &y[i..y[i..].find("\n      - ").map_or(y.len(), |e| i + e)];
        assert!(rest.contains("persist-credentials: false"), "{rest}");
    }
}

/// gate-slice.sh must return the gate's status (mutant M-R4: `exit 0`
/// survives every test). Static stand-in: a behaviour test needs
/// `/usr/bin/time`, which the development host lacks.
#[test]
fn zz_gate_slice_returns_the_gates_status() {
    let s = std::fs::read_to_string(repo().join(".github/scripts/gate-slice.sh")).unwrap();
    assert!(s.contains("status=\"${PIPESTATUS[0]}\""));
    assert_eq!(s.trim_end().lines().last(), Some("exit \"$status\""));
}
