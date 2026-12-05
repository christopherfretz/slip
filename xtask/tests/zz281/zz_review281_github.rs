// WP-281 review probes (not for merge).

/// SF-2: queue wait is recorded only for green runs. The timing step has
/// no condition, so a failed `every job succeeded` or records verdict skips
/// it, and red runs (whose jobs waited just the same) leave no record.
#[test]
fn zz281_runner_timing_runs_after_a_failed_verdict() {
    let (_, jobs) = workflow();
    let check = workflow_steps(job(&jobs, "check"));
    let timing = check.iter().find(|s| s.contains("name: record runner timing")).unwrap();
    assert!(
        timing.lines().any(|l| {
            let l = l.trim();
            l.starts_with("if:") && (l.contains("always()") || l.contains("!cancelled()"))
        }),
        "the timing step is skipped whenever the verdict fails:\n{timing}"
    );
}
