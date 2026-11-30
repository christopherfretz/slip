//! `xtask/src/tools.rs` (`spec/harness.md` §1 principle 3; WP-213 fix
//! round 2, SF-B3/SF-B4): the rule for a test that cannot run for want of
//! an installed tool, which every such test in the workspace goes through.
//! The rule is checked on given environments, and the process-level
//! `missing` and `require` by running this binary's own child tests under
//! each variable.

#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use xtask::tools;

const CHILD: &str = "SLIP_XTASK_TOOLS_CHILD";
const NO_SUCH_TOOL: &str = "/nonexistent/slip-no-such-tool";

type Pairs = &'static [(&'static str, &'static str)];

fn env_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
    move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| OsString::from(v))
}

// The rule: a skip line without either variable at `1`, a failure naming
// the variable with it (SLIP_REQUIRE_ALL before SLIP_CI); any other value
// is not set.
#[test]
fn wp213_fr2_tools_rule() {
    assert_eq!((tools::CI, tools::REQUIRE_ALL), ("SLIP_CI", "SLIP_REQUIRE_ALL"));
    let cases: [(Pairs, Option<&str>); 7] = [
        (&[], None),
        (&[("SLIP_CI", "1")], Some("SLIP_CI")),
        (&[("SLIP_REQUIRE_ALL", "1")], Some("SLIP_REQUIRE_ALL")),
        (&[("SLIP_CI", "1"), ("SLIP_REQUIRE_ALL", "1")], Some("SLIP_REQUIRE_ALL")),
        (&[("SLIP_CI", "0")], None),
        (&[("SLIP_CI", "true"), ("SLIP_REQUIRE_ALL", "")], None),
        (&[("CI", "1"), ("SLIP_CI_JOBS", "1")], None),
    ];
    for (pairs, want) in cases {
        let env = env_of(pairs);
        assert_eq!(tools::required_by(&env), want, "{pairs:?}");
        let got = tools::missing_in(&env, "t", "no x");
        match want {
            None => assert_eq!(got, Ok("SKIP t: no x".to_owned()), "{pairs:?}"),
            Some(var) => assert_eq!(
                got,
                Err(format!("t: required by {var}=1 but cannot run: no x")),
                "{pairs:?}"
            ),
        }
        assert_eq!(tools::on_in(&env, tools::CI), pairs.contains(&("SLIP_CI", "1")));
    }
}

// The probe: a program that runs `--version` and exits 0 is installed; one
// that exits 1, or does not exist, is not.
#[test]
fn wp213_fr2_tools_installed() {
    let dir = scratch("installed");
    let script = |name: &str, status: i32| {
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n[ \"$1\" = --version ] || exit 3\nexit {status}\n"))
            .unwrap();
        let mut perm = std::fs::metadata(&p).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
        std::fs::set_permissions(&p, perm).unwrap();
        p.to_str().unwrap().to_owned()
    };
    let yes = script("yes-tool", 0);
    let no = script("no-tool", 1);
    assert!(tools::installed(&yes));
    assert!(!tools::installed(&no));
    assert!(!tools::installed(NO_SUCH_TOOL));
    assert!(tools::require("wp213_fr2_tools_installed", &yes));
    std::fs::remove_dir_all(&dir).unwrap();
}

// `missing` and `require` in a process: run this binary's child tests with
// each variable. Without either, the child passes and prints the skip line;
// with `SLIP_CI=1` or `SLIP_REQUIRE_ALL=1` it fails and names the variable.
// This is what makes a guard that went through the helper honour `SLIP_CI`
// (re-check b's mutant B6).
#[test]
fn wp213_fr2_tools_missing_and_require_in_a_process() {
    for child in ["wp213_fr2_tools_child_missing", "wp213_fr2_tools_child_require"] {
        let reason = if child.ends_with("missing") {
            "no tool".to_owned()
        } else {
            format!("no {NO_SUCH_TOOL}")
        };
        for var in [None, Some(tools::CI), Some(tools::REQUIRE_ALL)] {
            let mut cmd = Command::new(std::env::current_exe().unwrap());
            cmd.args(["--exact", child, "--nocapture", "--test-threads", "1"])
                .env(CHILD, "1")
                .env_remove(tools::CI)
                .env_remove(tools::REQUIRE_ALL);
            if let Some(v) = var {
                cmd.env(v, "1");
            }
            let out = cmd.output().unwrap();
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            match var {
                None => {
                    assert!(out.status.success(), "{child}: {text}");
                    assert!(text.contains(&format!("SKIP child: {reason}\n")), "{child}: {text}");
                }
                Some(v) => {
                    assert!(!out.status.success(), "{child} {v}=1: {text}");
                    let failure = format!("child: required by {v}=1 but cannot run: {reason}");
                    assert!(text.contains(&failure), "{child} {v}=1: {text}");
                }
            }
        }
    }
}

/// A child of `wp213_fr2_tools_missing_and_require_in_a_process`: passes
/// unless run by it.
#[test]
fn wp213_fr2_tools_child_missing() {
    if std::env::var_os(CHILD).is_some() {
        tools::missing("child", "no tool");
    }
}

/// A child of `wp213_fr2_tools_missing_and_require_in_a_process`: passes
/// unless run by it.
#[test]
fn wp213_fr2_tools_child_require() {
    if std::env::var_os(CHILD).is_some() {
        assert!(!tools::require("child", NO_SUCH_TOOL));
    }
}

fn scratch(tag: &str) -> PathBuf {
    let base = std::env::var_os("SLIP_TEST_ROOT")
        .filter(|v| !v.is_empty())
        .map_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")), PathBuf::from);
    let dir = base.join(format!("xtask-tools-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
