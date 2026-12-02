//! Review 240c probes (not for landing as-is).

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::process::Command;

/// c1: spec/harness.md §1 principle 3 and §6.3 say `ci` runs `transform`
/// and `clang-lint` "without `SLIP_REQUIRE_ALL=1`". A caller's
/// `SLIP_REQUIRE_ALL=1` is passed through to both steps.
#[test]
fn zz_c1_caller_require_all_reaches_transform_and_clang_lint() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("zz-review-240c-c1");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("log");
    let cargo = dir.join("cargo");
    std::fs::write(
        &cargo,
        format!(
            "#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n\
             echo \"$* REQUIRE_ALL=${{SLIP_REQUIRE_ALL-unset}}\" >> '{}'\nexit 0\n",
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["ci", "--step", "transform", "--step", "clang-lint"])
        .env("CARGO", &cargo)
        .env("SLIP_REQUIRE_ALL", "1")
        .env_remove("SLIP_CI_REQUIRE_NO_SKIPS")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}");
    let logged = std::fs::read_to_string(&log).unwrap_or_default();
    assert_eq!(
        logged,
        "xtask transform REQUIRE_ALL=unset\nxtask transform --clang-lint REQUIRE_ALL=unset\n",
        "caller's SLIP_REQUIRE_ALL=1 reached transform/clang-lint"
    );
}
