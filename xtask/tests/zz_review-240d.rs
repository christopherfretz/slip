//! Review 240d probes (not for landing as-is).

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use xtask::ci;

fn dir(tag: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("zz-review-240d-{tag}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn script(p: &Path, body: &str) {
    std::fs::write(p, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// d1 (= c1 on the FR3 head): a caller's `SLIP_REQUIRE_ALL` (1, 0, "", "yes")
/// never reaches transform/clang-lint.
#[test]
fn zz_d1_caller_require_all_never_reaches_transform_and_clang_lint() {
    for (i, v) in ["1", "0", "", "yes"].iter().enumerate() {
        let d = dir(&format!("d1-{i}"));
        let log = d.join("log");
        let cargo = d.join("cargo");
        script(
            &cargo,
            &format!(
                "[ \"$1\" = --probe ] && exit 0\n\
                 echo \"$* REQUIRE_ALL=${{SLIP_REQUIRE_ALL-unset}}\" >> '{}'\nexit 0\n",
                log.display()
            ),
        );
        let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(["ci", "--step", "transform", "--step", "clang-lint"])
            .env("CARGO", &cargo)
            .env("SLIP_REQUIRE_ALL", v)
            .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{v:?}: {stdout}");
        assert_eq!(
            std::fs::read_to_string(&log).unwrap_or_default(),
            "xtask transform REQUIRE_ALL=unset\nxtask transform --clang-lint REQUIRE_ALL=unset\n",
            "{v:?}"
        );
    }
}

/// d2: every combination of `clang++-19` / `clang-19` in {present, absent,
/// broken (exit 1), not executable}: the host line's field says `missing`
/// iff preflight names that tool, and otherwise shows that tool's own output.
#[test]
fn zz_d2_clang_matrix_host_line_agrees_with_preflight() {
    #[derive(Clone, Copy, Debug)]
    enum S {
        Ok,
        Absent,
        Broken,
        NoExec,
    }
    let all = [S::Ok, S::Absent, S::Broken, S::NoExec];
    for a in all {
        for b in all {
            let d = dir(&format!("d2-{a:?}-{b:?}"));
            let bin = d.join("bin");
            std::fs::create_dir_all(&bin).unwrap();
            for (name, s) in [("clang++-19", a), ("clang-19", b)] {
                let p = bin.join(name);
                match s {
                    S::Ok => script(&p, &format!("echo 'v19 {name}'\nexit 0\n")),
                    S::Absent => {}
                    S::Broken => script(&p, "exit 1\n"),
                    S::NoExec => {
                        std::fs::write(&p, format!("#!/bin/sh\necho 'v19 {name}'\n")).unwrap();
                        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644))
                            .unwrap();
                    }
                }
            }
            let mut env = ci::StepEnv::isolated(Some(bin.as_os_str().to_os_string()));
            env.host_root = d.join("root");
            let info = ci::probe_host(&d, &env);
            let line = ci::format_host_line(&info);
            let pre = ci::check_preflight(&info, &env);
            for (name, s) in [("clang++-19", a), ("clang-19", b)] {
                let want_ok = matches!(s, S::Ok);
                let field_ok = line.contains(&format!("; {name}=v19 {name};"));
                let field_missing = line.contains(&format!("; {name}=missing;"));
                let named = pre.iter().any(|m| m.contains(&format!("missing `{name}`")));
                assert_eq!(field_ok, want_ok, "{a:?}/{b:?} {name}: {line}");
                assert_eq!(field_missing, !want_ok, "{a:?}/{b:?} {name}: {line}");
                assert_eq!(named, !want_ok, "{a:?}/{b:?} {name}: {pre:?}");
            }
        }
    }
}

/// d3: `SLIP_CLANG` (§6.4: the clang oracle's compiler before `clang++-19`)
/// is not checked by preflight and is passed through to `transform` and
/// `clang-lint` by `ci`; the host line does not name it.
#[test]
fn zz_d3_slip_clang_passes_through_unchecked() {
    let d = dir("d3");
    let log = d.join("log");
    let cargo = d.join("cargo");
    script(
        &cargo,
        &format!(
            "[ \"$1\" = --probe ] && exit 0\n\
             echo \"$* SLIP_CLANG=${{SLIP_CLANG-unset}}\" >> '{}'\nexit 0\n",
            log.display()
        ),
    );
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["ci", "--step", "transform", "--step", "clang-lint"])
        .env("CARGO", &cargo)
        .env("SLIP_CLANG", "/opt/some-other-clang++")
        .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let first = stdout.lines().next().unwrap_or("");
    assert!(!first.contains("SLIP_CLANG"), "{first}");
    assert_eq!(
        std::fs::read_to_string(&log).unwrap_or_default(),
        "xtask transform SLIP_CLANG=/opt/some-other-clang++\n\
         xtask transform --clang-lint SLIP_CLANG=/opt/some-other-clang++\n"
    );
}
