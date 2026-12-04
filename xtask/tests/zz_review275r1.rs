//! Review probes for WP-275 fix round 1 (re-check). Not for landing as is:
//! each is meant to become a permanent, non-`zz` test of the fix it asks for.

#![cfg(unix)]

mod common;

use common::Fixture;
use slip_exec::jobserver::Pool;
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use xtask::test_runner::{self, BinarySpec, FailureReason, RunOptions};

fn repo() -> PathBuf {
    xtask::repo_root()
}

fn script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    let full = format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}");
    f.write(rel, &full);
    let path = f.path(rel);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&path);
    path
}

fn spec_for(name: &str, exe: PathBuf) -> BinarySpec {
    BinarySpec {
        name: name.to_owned(),
        timing_key: format!("pkg::test::{name}"),
        display_path: name.to_owned(),
        target_key: None,
        executable: exe,
        args: Vec::new(),
        cwd: None,
        env: Vec::new(),
        expected_tests: None,
    }
}

fn run_capped(f: &Fixture, spec: BinarySpec, cap_kb: u64) -> test_runner::RunSummary {
    let path: Vec<(OsString, OsString)> =
        std::env::var_os("PATH").map(|p| (OsString::from("PATH"), p)).into_iter().collect();
    let mut out = Vec::new();
    let mut opts = RunOptions::new(1, None);
    opts.scratch_base = Some(f.root());
    opts.base_env = &path;
    opts.rss_cap_kb = Some(cap_kb);
    test_runner::run_binaries_with_options(vec![spec], &Pool::none(), &opts, &mut out)
}

/// Reads a pid a python child wrote, waiting for it.
fn pid_from(file: &std::path::Path) -> Option<u32> {
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until {
        if let Ok(t) = std::fs::read_to_string(file)
            && let Ok(p) = t.trim().parse()
        {
            return Some(p);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

fn alive(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/status"))
        .is_ok_and(|s| !s.lines().any(|l| l.starts_with("State:") && l.contains("zombie")))
}

fn kill(pid: u32) {
    let _ = std::process::Command::new("kill").args(["-KILL", &pid.to_string()]).status();
}

/// Q3 (setsid / process-group change). The cap samples the whole tree
/// (`/proc/<pid>/task/*/children`), but kills only the binary's process
/// group. A child that left the group (`setsid`, `setpgid`; `slip`'s own
/// workers, which `slip_exec` starts in their own group) is counted, so the
/// binary fails, but is left running with the memory the cap was meant to
/// free. `scripts/capped-run.sh` kills every pid of the tree it sampled.
#[test]
fn zz_r1_cap_kill_reaches_a_child_in_its_own_session() {
    let f = Fixture::new("zz-r1-setsid");
    let pidfile = f.path("pid");
    let exe = script(
        &f,
        "bin/grow-setsid",
        &format!(
            "python3 -I -c 'import os, sys, time; os.setsid(); \
             open(sys.argv[1], \"w\").write(str(os.getpid())); \
             b = b\"x\" * (256 << 20); time.sleep(40)' '{}' &\nwait\n",
            pidfile.display()
        ),
    );
    let summary = run_capped(&f, spec_for("grow-setsid", exe), 64 * 1024);
    let pid = pid_from(&pidfile).expect("the child wrote its pid");
    std::thread::sleep(Duration::from_millis(500));
    let survived = alive(pid);
    kill(pid);
    assert!(!summary.ok, "the binary over the cap passed");
    assert!(
        matches!(summary.failures[0].2, FailureReason::RssCap { .. }),
        "{:?}",
        summary.failures
    );
    assert!(!survived, "pid {pid} (setsid child, 256 MiB) outlived the cap's kill");
}

/// Q3 (double fork). A grandchild whose parent exited is re-parented to
/// init and drops out of `/proc/<pid>/task/*/children`: its memory is not
/// counted, so the binary passes with 256 MiB resident under a 64 MiB cap.
/// `capped-run.sh` misses it the same way (parity, not a regression).
#[test]
fn zz_r1_cap_counts_a_double_forked_child() {
    let f = Fixture::new("zz-r1-double-fork");
    let pidfile = f.path("pid");
    let exe = script(
        &f,
        "bin/grow-orphan",
        &format!(
            "( python3 -I -c 'import os, sys, time; \
             open(sys.argv[1], \"w\").write(str(os.getpid())); \
             b = b\"x\" * (256 << 20); time.sleep(8)' '{}' & )\nsleep 5\necho done\n",
            pidfile.display()
        ),
    );
    let summary = run_capped(&f, spec_for("grow-orphan", exe), 64 * 1024);
    if let Some(pid) = pid_from(&pidfile) {
        kill(pid);
    }
    assert!(!summary.ok, "a binary whose orphaned grandchild held 256 MiB passed a 64 MiB cap");
}

// --- static probes of .github/workflows/ci.yml (pass on the head) ---------

fn yml() -> String {
    std::fs::read_to_string(repo().join(".github/workflows/ci.yml")).unwrap()
}

/// The steps of the workflow: each `      - ` item with its continuation
/// lines (the indentation every job's steps use).
fn steps(yml: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in yml.lines() {
        if line.starts_with("      - ") {
            out.push(format!("{line}\n"));
        } else if line.starts_with("        ") && !out.is_empty() {
            out.last_mut().unwrap().push_str(line);
            out.last_mut().unwrap().push('\n');
        } else if !line.starts_with("       ") {
            // A line at a shallower indentation ends the current step.
            if let Some(last) = out.last()
                && !last.ends_with("\n\n")
            {
                out.last_mut().unwrap().push('\n');
            }
        }
    }
    out
}

/// SF-1 R2 in any key order: no `if:` anywhere in a gate step (the head's
/// test reads only the lines above the command, so `if: false` after
/// `run:` survives it).
#[test]
fn zz_r1_gate_step_block_has_no_if() {
    let y = yml();
    let gates: Vec<String> =
        steps(&y).into_iter().filter(|s| s.contains(".github/scripts/gate-slice.sh")).collect();
    assert_eq!(gates.len(), 5);
    for s in &gates {
        for l in s.lines() {
            let t = l.trim_start().trim_start_matches("- ");
            assert!(!t.starts_with("if:"), "a gate step has a condition:\n{s}");
            assert!(!t.starts_with("shell:"), "a gate step changes its shell:\n{s}");
        }
    }
}

/// SF-1 R4 at the call site: the gate step runs `gate-slice.sh` and nothing
/// after it (`|| true`, `; true`, `| tee` would each make the step's status
/// something other than the gate's).
#[test]
fn zz_r1_gate_step_runs_only_the_gate() {
    let y = yml();
    for s in steps(&y).into_iter().filter(|s| s.contains(".github/scripts/gate-slice.sh")) {
        let cmd = s.replace('\n', " ");
        let after = &cmd[cmd.find(".github/scripts/gate-slice.sh").unwrap()..];
        for bad in ["||", "|", ";", "&&", "&", "exit", "true"] {
            assert!(
                !after.split_whitespace().any(|w| w == bad || w.starts_with(bad)),
                "a gate step runs `{bad}` after the gate:\n{s}"
            );
        }
    }
}

/// SF-3 and MF-1 cannot be undone below the top level: no job or step sets
/// `SLIP_TEST_RSS_CAP_KB` again, and no step resets
/// `SLIP_CI_REQUIRE_NO_SKIPS` (the head pins only the top-level and
/// job-level lines).
#[test]
fn zz_r1_no_job_or_step_overrides_the_cap_or_the_skip_rule() {
    let y = yml();
    assert_eq!(y.matches("SLIP_TEST_RSS_CAP_KB:").count(), 1, "the cap is set more than once");
    assert_eq!(
        y.matches("SLIP_CI_REQUIRE_NO_SKIPS:").count(),
        2,
        "the skip rule is set other than on test and kiln"
    );
}

/// MF-1: the mount script fails unless the link folds (the head's test
/// pins the mount's flags but not this check; SLIP_CI_REQUIRE_NO_SKIPS is
/// the second line of defence).
#[test]
fn zz_r1_folding_script_checks_the_inode() {
    let s = std::fs::read_to_string(repo().join(".github/scripts/folding-volume.sh")).unwrap();
    assert!(s.contains("set -euo pipefail"));
    assert!(
        s.contains(
            "if [ \"$(stat -c %i \"$link/folding-probe\")\" != \"$(stat -c %i \"$link/FOLDING-PROBE\")\" ]; then"
        ),
        "no inode check"
    );
    assert!(s.contains("does not fold case\" >&2\n  exit 1\n"));
}
