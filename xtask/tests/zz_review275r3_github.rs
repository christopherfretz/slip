// Re-check 3 of WP-275 fix round 3 (reviewer probes; included from
// ci_github.rs). Each can become a permanent non-zz test.

/// Passes on e04574564; kills every "a step before the gate" mutant
/// (G-ENV-*, G-CFG-*, G-HOME-*, G-TOML): a work job's steps are exactly the
/// checkout, the setup action, the folding volume (test and kiln), the
/// gate and the upload. A step that writes `$GITHUB_ENV`, `$GITHUB_PATH`,
/// `.cargo/config.toml`, `$CARGO_HOME/config.toml` or `Cargo.toml` before
/// the gate changes what the gate builds or runs without an `env:` key.
#[test]
fn zz_r3_work_jobs_run_only_the_reviewed_steps() {
    let (_, jobs) = workflow();
    for id in ["lint", "test", "kiln", "transform", "release"] {
        let steps = workflow_steps(job(&jobs, id));
        let mut kinds: Vec<&str> = Vec::new();
        for s in &steps {
            let first = s.lines().next().unwrap().trim();
            let kind = if first.starts_with("- uses: actions/checkout@") {
                "checkout"
            } else if first == "- uses: ./.github/actions/slip-ci" {
                "setup"
            } else if first == "- run: .github/scripts/folding-volume.sh" {
                "folding"
            } else if s.contains(".github/scripts/gate-slice.sh") {
                "gate"
            } else if s.contains("uses: actions/upload-artifact@") {
                "upload"
            } else {
                panic!("job `{id}` has a step outside the reviewed list:\n{s}")
            };
            kinds.push(kind);
        }
        let want: &[&str] = if matches!(id, "test" | "kiln") {
            &["checkout", "setup", "folding", "gate", "upload"]
        } else {
            &["checkout", "setup", "gate", "upload"]
        };
        assert_eq!(kinds, want, "job `{id}`");
    }
}

/// FAILS on e04574564 only under mutants; passes on the head. The
/// environment-file pin reads only lines that spell `$GITHUB_ENV`:
/// `${GITHUB_ENV}` (A-ENV-BRACE) and `$GITHUB_PATH` (A-PATH) escape it.
/// Every mention of the runner's environment and path files is the one
/// reviewed line.
#[test]
fn zz_r3_only_the_reviewed_line_writes_the_job_environment() {
    let (yml, _) = workflow();
    let action =
        std::fs::read_to_string(repo().join(".github/actions/slip-ci/action.yml")).unwrap();
    for file in [".github/workflows/ci.yml", ".github/actions/slip-ci/action.yml"] {
        let text = if file.ends_with("ci.yml") { &yml } else { &action };
        let code: Vec<&str> =
            text.lines().map(str::trim).filter(|l| !l.starts_with('#')).collect();
        let env_lines: Vec<&&str> = code.iter().filter(|l| l.contains("GITHUB_ENV")).collect();
        let path_lines: Vec<&&str> = code.iter().filter(|l| l.contains("GITHUB_PATH")).collect();
        assert!(path_lines.is_empty(), "{file}: {path_lines:?}");
        let want = usize::from(file.ends_with("action.yml"));
        assert_eq!(env_lines.len(), want, "{file}: {env_lines:?}");
    }
}
