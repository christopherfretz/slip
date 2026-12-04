// Re-check 2 of WP-275 fix round 2 (reviewer probe; included from
// test_runner.rs).

/// FAILS on f67e0e4e6. A target runner that runs nothing (`true`, as a
/// workflow-level `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER: "true"`
/// would set; `resolve_runner` accepts it) makes a failing test binary pass:
/// the binary printed no libtest summary, yet the step's result is `ok`.
/// No ci_github test refuses that variable in the workflow, and the records
/// cannot see it, so `check` would be green with no test run.
#[test]
fn zz_r2_a_binary_that_printed_no_test_summary_does_not_pass() {
    let f = Fixture::new("zz-r2-runner-true");
    let failing = script(&f, "bin/failing", "echo 'test result: FAILED. 0 passed; 1 failed'\nexit 101\n");
    let path: Vec<(OsString, OsString)> =
        std::env::var_os("PATH").map(|p| (OsString::from("PATH"), p)).into_iter().collect();
    let runner = [OsString::from("true")];
    let mut out = Vec::new();
    let mut opts = RunOptions::new(1, Some(&runner));
    opts.scratch_base = Some(f.root());
    opts.base_env = &path;
    let summary = test_runner::run_binaries_with_options(
        vec![spec_for("failing", failing)],
        &Pool::none(),
        &opts,
        &mut out,
    );
    let text = String::from_utf8_lossy(&out);
    assert!(!summary.ok, "a binary that printed no `test result:` line passed:\n{text}");
}
