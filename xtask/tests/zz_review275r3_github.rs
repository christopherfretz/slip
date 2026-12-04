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

/// Passes on e04574564; kills A-CFG (the action appends `[profile.dev]
/// debug-assertions = false` to `$CARGO_HOME/config.toml`), which survives
/// every permanent test and preflight: the setup action writes only its
/// step outputs, the reviewed `$GITHUB_ENV` line and /dev/null, and edits
/// no file in place. (The semantic fix is the gate's: see the report.)
#[test]
fn zz_r3_the_action_writes_only_its_outputs_and_the_linker_line() {
    let action =
        std::fs::read_to_string(repo().join(".github/actions/slip-ci/action.yml")).unwrap();
    let mut targets: Vec<String> = Vec::new();
    for line in action.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        assert!(!line.contains("sed -i"), "the action edits a file: {line}");
        for word in line.split_whitespace() {
            assert!(!["tee", "cp", "mv", "dd", "ln"].contains(&word), "the action writes a file: {line}");
        }
        let mut rest = line;
        while let Some(at) = rest.find('>') {
            let after = rest[at + 1..].trim_start_matches('>').trim_start();
            targets.push(after.split_whitespace().next().unwrap_or_default().to_owned());
            rest = &rest[at + 1..];
        }
    }
    targets.retain(|t| !t.is_empty());
    targets.sort();
    targets.dedup();
    assert_eq!(targets, ["\"$GITHUB_ENV\"", "\"$GITHUB_OUTPUT\"", "/dev/null"], "{targets:?}");
}

/// FAILS on e04574564 when `cargo test` runs from a shell that sourced
/// scripts/env.sh (every local run). `gate_slice` starts `bash
/// gate-slice.sh` with the test's whole environment, so bash imports the
/// exported `cargo` function (`BASH_FUNC_cargo%%`), which shadows the
/// stand-in on PATH: it names a target directory after the fixture
/// (`$SLIP_BUILD_ROOT/target-<fixture>`) and a folding directory on the
/// workspace mount (`$SLIP_WORKSPACE_ROOT/.build/folding/target-<fixture>`),
/// makes both, and only then runs the stand-in. The fixture is removed on
/// drop; those two are not (337 of each on 2026-12-04). Hermetic form:
/// `zz_r3_a_callers_shell_function_does_not_replace_the_stand_in`.
#[test]
fn zz_r3_gate_slice_leaves_nothing_outside_its_fixture() {
    let f = Fixture::empty("zz-r3-slice-leak");
    let name = f.root().file_name().unwrap().to_string_lossy().into_owned();
    let (code, _) = gate_slice(&f, "lint", &["--step", "lint"], "lint: ok (1.0s)\n", 0);
    assert_eq!(code, 0);
    let mut leaked = Vec::new();
    if let Some(b) = std::env::var_os("SLIP_BUILD_ROOT") {
        leaked.push(PathBuf::from(b).join(format!("target-{name}")));
    }
    if let Some(w) = std::env::var_os("SLIP_WORKSPACE_ROOT") {
        leaked.push(PathBuf::from(w).join(format!(".build/folding/target-{name}")));
    }
    let leaked: Vec<_> = leaked.into_iter().filter(|p| p.exists()).collect();
    assert!(leaked.is_empty(), "gate_slice left {leaked:?}");
}

/// FAILS on e04574564, on any host. The same spawn as `gate_slice`, with
/// one exported shell function in the caller's environment: the script
/// runs the caller's `cargo`, not the test's stand-in. Fix: the helpers
/// that start the workflow's scripts clear the environment (`env_clear`,
/// then PATH and what the script needs), and this becomes their test.
#[test]
fn zz_r3_a_callers_shell_function_does_not_replace_the_stand_in() {
    let f = Fixture::empty("zz-r3-slice-function");
    executable(&f, "bin/cargo", "#!/bin/sh\nprintf 'lint: ok (1.0s)\\n'\nexit 0\n");
    let leak = f.path("caller-function-ran");
    let out = std::process::Command::new("bash")
        .arg(repo().join(".github/scripts/gate-slice.sh"))
        .args(["lint", "--step", "lint"])
        .current_dir(f.root())
        .env("PATH", path_with(&f.path("bin")))
        .env("BASH_FUNC_cargo%%", format!("() {{ mkdir -p '{}'; command cargo \"$@\"; }}", leak.display()))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(!leak.exists(), "gate-slice.sh ran the caller's `cargo` function");
}
