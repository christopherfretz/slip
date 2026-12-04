// Re-check 2 of WP-275 fix round 2 (reviewer probes; included from
// ci_github.rs). Each can become a permanent non-zz test.

/// FAILS on f67e0e4e6. A job whose gate ran without `--step preflight`
/// (so without the profile refusal, the cap's VmRSS check, the clang and
/// Kiln checks) must not pass `check`: check-records.py's own docstring says
/// "`preflight` runs in every one", but it accepts a record without it.
#[test]
fn zz_r2_check_records_requires_preflight_in_every_record() {
    let f = Fixture::empty("zz-r2-records-nopre");
    for (job, args) in rest_of_the_gate(&["test"]) {
        write_record(f.root(), &job, &args, 0);
    }
    let a: Vec<String> = ["--step", "test"].map(String::from).to_vec();
    write_record(f.root(), "test", &a, 0);
    let (pass, err) = check_records(f.root());
    assert!(!pass, "a test job without preflight passed check-records: {err}");
}

/// Passes on f67e0e4e6; kills P-nopre (`--step preflight` dropped from the
/// test job, with or without a job-level CARGO_PROFILE_DEV_OPT_LEVEL).
#[test]
fn zz_r2_every_gate_step_runs_preflight() {
    let (yml, _) = workflow();
    for s in gate_steps(&yml) {
        let cmd = s.replace('\n', " ");
        let at = cmd.find(".github/scripts/gate-slice.sh").unwrap();
        let first = cmd[at..].find("--step ").expect("a gate step names its steps");
        assert!(
            cmd[at + first..].starts_with("--step preflight "),
            "a gate step without preflight first:\n{s}"
        );
    }
}

/// Passes on f67e0e4e6; kills CHK-if (`if: github.event_name == 'push'` on
/// the check-records step) and CHK-if-results: no step of `check` has a
/// condition, a shell or a working directory of its own, in any key order.
#[test]
fn zz_r2_no_step_of_check_has_a_condition() {
    let (_, jobs) = workflow();
    let check = job(&jobs, "check");
    let mut n = 0;
    for s in workflow_steps(&format!("\n{check}")) {
        n += 1;
        for l in s.lines() {
            let t = l.trim_start().trim_start_matches("- ");
            for key in ["if:", "shell:", "working-directory:", "continue-on-error"] {
                assert!(!t.starts_with(key), "a step of check has `{key}`:\n{s}");
            }
        }
    }
    assert_eq!(n, 4, "check's steps: results, checkout, download, records");
}
