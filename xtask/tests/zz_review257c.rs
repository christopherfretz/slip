//! Re-check c of WP-257 FR2 (2026-12-03). Each case states the behaviour the
//! gate SHOULD have (preflight fails when the transform's `clang++-19` sees a
//! toolchain Kiln does not select); a failing assertion is a finding.

#![cfg(unix)]

mod common;

use common::Fixture;
use std::ffi::{OsStr, OsString};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use xtask::ci::{self, Options};

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("workspace root")
}

fn write_script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    let full = format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}");
    f.write(rel, &full);
    let path = f.path(rel);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&path);
    path
}

fn real_host_step_env() -> ci::StepEnv {
    let mut env = ci::StepEnv::from_process();
    env.bless = None;
    env.require_no_skips.clear();
    env.probe_runner = Some(PathBuf::from(env!("CARGO_BIN_EXE_xtask")));
    env
}

fn gate_lookup(env: &ci::StepEnv, name: &str) -> Option<OsString> {
    env.gate_env.iter().rev().find(|(k, _)| k == OsStr::new(name)).map(|(_, v)| v.clone())
}

fn find_on(path: &OsStr, name: &str) -> PathBuf {
    std::env::split_paths(path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("{name} not on PATH"))
}

fn prepend_path(env: &mut ci::StepEnv, dir: &Path) {
    let sys = gate_lookup(env, "PATH").unwrap_or_default();
    let joined =
        std::env::join_paths(std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&sys)))
            .unwrap();
    env.set_gate_var("PATH", joined);
}

fn run_preflight(env: &ci::StepEnv) -> (bool, String) {
    let cargo = env.cargo();
    let opts = Options { steps: vec!["preflight"], keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    let ok =
        ci::run(&opts, repo_root(), &cargo, Path::new(env!("CARGO_BIN_EXE_xtask")), env, &mut out);
    (ok, String::from_utf8(out).unwrap())
}

/// Preflight with a `clang++-19` wrapper that adds `args` before the caller's.
fn preflight_with_wrapper(tag: &str, args: &str, gate_vars: &[(&str, &str)]) -> (bool, String) {
    let f = Fixture::empty(tag);
    let mut env = real_host_step_env();
    let real = find_on(&gate_lookup(&env, "PATH").unwrap(), "clang++-19");
    write_script(&f, "bin/clang++-19", &format!("exec '{}' {args} \"$@\"\n", real.display()));
    prepend_path(&mut env, &f.path("bin"));
    for (k, v) in gate_vars {
        env.set_gate_var(*k, *v);
    }
    let r = run_preflight(&env);
    std::mem::forget(f);
    r
}

/// The scratch directory every case below may point at.
fn scratch(tag: &str) -> PathBuf {
    let f = Fixture::empty(tag);
    let p = f.root().to_path_buf();
    std::fs::create_dir_all(p.join("res/include")).unwrap();
    std::fs::write(p.join("res/include/stddef.h"), "#error not clang's builtin\n").unwrap();
    std::fs::create_dir_all(p.join("sr/usr/include")).unwrap();
    std::fs::create_dir_all(p.join("inc")).unwrap();
    std::fs::create_dir_all(p.join("gcc-empty")).unwrap();
    std::fs::write(p.join("libcxx.cfg"), "-stdlib=libc++\n").unwrap();
    std::fs::write(p.join("after.cfg"), format!("-idirafter {}\n", p.join("inc").display()))
        .unwrap();
    std::mem::forget(f);
    p
}

/// Control: the plain host passes (so a FAIL below is the variant's doing).
#[test]
fn zz_review257c_control_plain_host_passes() {
    let (ok, text) = run_preflight(&real_host_step_env());
    assert!(ok, "control: plain host must pass preflight:\n{text}");
}

/// The SF-3 class, every variant the brief names. Each must fail preflight.
#[test]
fn zz_review257c_sf3_variants_fail_preflight() {
    let s = scratch("r257c-scratch");
    let d = |rel: &str| s.join(rel).display().to_string();
    let cases: Vec<(&str, String, Vec<(&str, String)>)> = vec![
        ("nobuiltininc", "-nobuiltininc".into(), vec![]),
        ("resource-dir-moved", format!("-resource-dir '{}'", d("res")), vec![]),
        ("nostdinc", "-nostdinc".into(), vec![]),
        ("sysroot", format!("--sysroot='{}'", d("sr")), vec![]),
        ("gcc-toolchain", format!("--gcc-toolchain='{}'", d("gcc-empty")), vec![]),
        ("config-stdlib-libcxx", format!("--config='{}'", d("libcxx.cfg")), vec![]),
        ("config-idirafter", format!("--config='{}'", d("after.cfg")), vec![]),
        ("env-cplus-include-path", String::new(), vec![("CPLUS_INCLUDE_PATH", d("inc"))]),
        ("env-cpath-empty-entry", String::new(), vec![("CPATH", ":".into())]),
        // A relative CPATH entry that does not exist in the repository root
        // (where the oracle is queried) but would in a test tree.
        ("env-cpath-relative", String::new(), vec![("CPATH", "zz_r257c_rel_inc".into())]),
    ];
    let mut wrong_ok = Vec::new();
    for (tag, args, vars) in &cases {
        let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let (ok, text) = preflight_with_wrapper(&format!("r257c-{tag}"), args, &vars);
        let first_fail = text.lines().find(|l| l.contains("preflight:")).unwrap_or("").to_owned();
        eprintln!("CASE {tag}: preflight {} | {first_fail}", if ok { "OK" } else { "FAIL" });
        if ok {
            wrong_ok.push(*tag);
        }
    }
    assert!(wrong_ok.is_empty(), "preflight passed while the oracle sees another toolchain: {wrong_ok:?}");
}

fn compiles(clang: &Path, args: &[&str], cwd: &Path, vars: &[(&str, &Path)]) -> bool {
    let mut cmd = std::process::Command::new(clang);
    cmd.args(args).arg("-fsyntax-only").arg("t.cpp").current_dir(cwd);
    for (k, v) in vars {
        cmd.env(k, v);
    }
    cmd.output().unwrap().status.success()
}

/// Each wrong-`ok` variant really changes the transform oracle's verdict.
/// `-nobuiltininc`: the oracle REJECTS a TU Kiln accepts (`<stddef.h>`).
/// `-resource-dir D`: the oracle ACCEPTS a TU that plain clang (and Kiln)
/// cannot compile (`<only_in_res.h>`), the silent direction.
/// Relative `CPATH=rel`: in a test tree holding `rel/`, the oracle ACCEPTS a
/// TU plain clang rejects, while the repo-root query saw nothing.
#[test]
fn zz_review257c_wrong_ok_variants_change_oracle_verdict() {
    let real = find_on(&gate_lookup(&real_host_step_env(), "PATH").unwrap(), "clang++-19");
    let f = Fixture::empty("r257c-verdict");
    f.write("a/t.cpp", "#include <stddef.h>\nmax_align_t m;\n");
    let a = f.path("a");
    assert!(compiles(&real, &[], &a, &[]), "plain clang accepts <stddef.h>");
    assert!(!compiles(&real, &["-nobuiltininc"], &a, &[]), "-nobuiltininc oracle rejects it");

    f.write("res/include/only_in_res.h", "int only_in_res;\n");
    f.write("b/t.cpp", "#include <only_in_res.h>\nint x = only_in_res;\n");
    let b = f.path("b");
    let res = f.path("res");
    let res_s = res.to_str().unwrap();
    assert!(!compiles(&real, &[], &b, &[]), "plain clang rejects <only_in_res.h>");
    assert!(compiles(&real, &["-resource-dir", res_s], &b, &[]), "moved resource dir accepts it");

    f.write("c/zz_r257c_rel_inc/only_rel.h", "int only_rel;\n");
    f.write("c/t.cpp", "#include <only_rel.h>\nint x = only_rel;\n");
    let c = f.path("c");
    assert!(!compiles(&real, &[], &c, &[]), "plain clang rejects <only_rel.h>");
    assert!(
        compiles(&real, &[], &c, &[("CPATH", Path::new("zz_r257c_rel_inc"))]),
        "relative CPATH oracle accepts it in the test tree"
    );
}
