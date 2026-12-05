//! Review 286 probe: the class (a scratch path keyed by process id or a
//! fixed name, shared by two libtest cases) written three ways that the
//! PR's guards do not see. Nothing in `cargo xtask lint` names
//! `process::id`, and the PR's two class tests call only the fixtures they
//! fixed, so this file builds, lints and passes; its cases can race.

mod common;

use std::path::PathBuf;

fn pid() -> u32 {
    std::process::id()
}

/// Variant 1: the pid through a helper.
fn through_helper() -> PathBuf {
    let dir = common::work_root().join(format!("zz286-helper-{}", pid()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("f.txt")
}

/// Variant 2: a fixed directory name under the per-process work root.
fn fixed_name() -> PathBuf {
    let dir = common::work_root().join("zz286-fixed");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("f.txt")
}

/// Variant 3: a fixed name under the target's tmp (shared across processes too).
fn target_tmp() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("zz286-target");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("f.txt")
}

fn write_then_read(path: &PathBuf, text: &str) -> String {
    std::fs::write(path, text).unwrap();
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn zz_review286_a() {
    for f in [through_helper(), fixed_name(), target_tmp()] {
        let _ = write_then_read(&f, "case a\n");
    }
}

#[test]
fn zz_review286_b() {
    for f in [through_helper(), fixed_name(), target_tmp()] {
        let _ = write_then_read(&f, "case b, longer\n");
    }
}
