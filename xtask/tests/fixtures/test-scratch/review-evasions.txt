// Review 289 probes: each fn builds a scratch path that two cases (or two
// processes) share. Lines tagged CAUGHT are controls the lint must flag;
// every other fn is an evasion candidate.
use std::path::{Path, PathBuf};
use std::process::{id};

fn e01_braced_import_pid() -> PathBuf {
    common::work_root().join(format!("e01-{}", id()))
}
fn e02_to_path_buf_binding() -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).to_path_buf();
    root.join("e02-fixed")
}
fn e03_push_literal() -> PathBuf {
    let mut p = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    p.push("e03-fixed");
    p
}
fn e04_concat() -> &'static Path {
    Path::new(concat!(env!("CARGO_TARGET_TMPDIR"), "/e04-fixed"))
}
fn e05_format_root() -> PathBuf {
    PathBuf::from(format!("{}/e05-fixed", env!("CARGO_TARGET_TMPDIR")))
}
const E06: &str = "e06-fixed";
fn e06_const_name() -> PathBuf {
    common::work_root().join(E06)
}
fn e07_format_no_args() -> PathBuf {
    common::work_root().join(format!("e07-fixed"))
}
fn e08_helper_param(name: &str) -> PathBuf {
    common::work_root().join(name)
}
fn e08_caller() -> PathBuf {
    e08_helper_param("e08-fixed")
}
fn e09_temp_dir() -> PathBuf {
    std::env::temp_dir().join("e09-fixed")
}
fn e10_absolute_literal() -> &'static Path {
    Path::new("/build/slip-helper/e10-fixed")
}
fn e11_renamed_root_helper() -> PathBuf {
    fn tmp() -> PathBuf {
        PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
    }
    tmp().join("e11-fixed")
}
fn e12_folding_root() -> PathBuf {
    common::folding_root().join("e12-fixed")
}
fn e13_join_path_new() -> PathBuf {
    common::work_root().join(Path::new("e13-fixed"))
}
fn e14_pkg_name() -> PathBuf {
    common::work_root().join(env!("CARGO_PKG_NAME"))
}
fn e15_typed_into() -> PathBuf {
    let root: PathBuf = env!("CARGO_TARGET_TMPDIR").into();
    root.join("e15-fixed")
}
fn e16_field() -> PathBuf {
    struct R { root: PathBuf }
    let r = R { root: common::work_root() };
    r.root.join("e16-fixed")
}
fn e17_borrowed_literal() -> PathBuf {
    common::work_root().join(&"e17-fixed")
}
fn e18_local_tempfile_helper() -> PathBuf {
    fn tempdir(label: &str) -> PathBuf {
        let d = common::work_root().join(label);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    tempdir("e18-fixed")
}
fn e19_let_pid_binding_caught() -> PathBuf {
    let pid = std::process::id(); // CAUGHT
    common::work_root().join(format!("e19-{pid}"))
}
fn e20_binding_caught() -> PathBuf {
    let root = common::work_root();
    root.join("e20-fixed") // CAUGHT
}
fn e21_std_path_prefix_caught() -> PathBuf {
    std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("e21-fixed") // CAUGHT
}
fn e22_ref_binding() -> PathBuf {
    let root = &common::work_root();
    root.join("e22-fixed")
}
fn e23_clone_binding() -> PathBuf {
    let root = common::work_root().clone();
    root.join("e23-fixed")
}
fn e24_two_violations_one_marker() -> PathBuf {
    // test-scratch: The per-call atomic sequence separates fixtures in this process.
    let p = common::work_root().join(format!("e24-{}", std::process::id())); let q = common::work_root().join("e24-fixed");
    p.join(q)
}
