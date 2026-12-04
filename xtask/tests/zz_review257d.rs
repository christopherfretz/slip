//! Re-check d of WP-257 FR3 (2026-12-03). Each case states the behaviour the
//! gate SHOULD have; a failing assertion is a finding. Probes print one
//! `CASE` line each so the log is the table.

#![cfg(unix)]

mod common;

use common::Fixture;
use std::ffi::{OsStr, OsString};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use xtask::ci::{self, Options};

const IDENTITY: &str = "is not the clang++ of Kiln's selected LLVM";

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("workspace root")
}

fn write_script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    let full = format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}");
    let path = f.path(rel);
    assert!(std::fs::symlink_metadata(&path).is_err(), "never overwrite {}", path.display());
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).unwrap();
    }
    {
        use std::io::Write as _;
        let mut fh =
            std::fs::OpenOptions::new().create_new(true).write(true).open(&path).unwrap();
        fh.write_all(full.as_bytes()).unwrap();
    }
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

fn real_clang(env: &ci::StepEnv) -> PathBuf {
    find_on(&gate_lookup(env, "PATH").unwrap(), "clang++-19")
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

fn first_fail(text: &str) -> String {
    text.lines()
        .filter(|l| l.contains("preflight:") && !l.contains("preflight: ok"))
        .map(|l| l.chars().take(220).collect::<String>())
        .collect::<Vec<_>>()
        .join(" || ")
}

/// Preflight with a `clang++-19` wrapper whose body is `body` (`$REAL` is the
/// real driver).
fn preflight_with_wrapper_body(tag: &str, body: &str) -> (bool, String) {
    let f = Fixture::empty(tag);
    let mut env = real_host_step_env();
    let real = real_clang(&env);
    write_script(&f, "bin/clang++-19", &format!("REAL='{}'\n{body}", real.display()));
    prepend_path(&mut env, &f.path("bin"));
    let r = run_preflight(&env);
    std::mem::forget(f);
    r
}

fn scratch(tag: &str) -> PathBuf {
    let f = Fixture::empty(tag);
    let p = f.root().to_path_buf();
    for d in ["res/include", "sr/usr/include", "inc", "gcc-empty", "pfx/sub", "cfg"] {
        std::fs::create_dir_all(p.join(d)).unwrap();
    }
    std::fs::write(p.join("inc/h.h"), "int from_inc = 1;\n").unwrap();
    std::fs::write(p.join("res/include/stddef.h"), "#error not clang's builtin\n").unwrap();
    std::fs::write(p.join("cfg/nobuiltininc.cfg"), "-nobuiltininc\n").unwrap();
    std::fs::write(p.join("cfg/resdir.cfg"), format!("-resource-dir {}\n", p.join("res").display()))
        .unwrap();
    std::fs::write(p.join("cfg/isystem.cfg"), format!("-isystem {}\n", p.join("inc").display()))
        .unwrap();
    std::fs::write(p.join("cfg/define.cfg"), "-DZZ_R257D=1\n").unwrap();
    std::fs::write(p.join("pre.h"), "#define ZZ_PRE 1\n").unwrap();
    std::mem::forget(f);
    p
}

/// Control: the plain host passes (so a FAIL below is the variant's doing).
#[test]
fn zz_review257d_control_plain_host_passes() {
    let (ok, text) = run_preflight(&real_host_step_env());
    assert!(ok, "control: plain host must pass preflight:\n{text}");
    eprintln!("CONTROL host line: {}", text.lines().find(|l| l.starts_with("host:")).unwrap_or(""));
}

/// Q2 + Q3: every wrapper / `--config` variant must fail preflight, and with
/// the identity message.
#[test]
fn zz_review257d_wrapper_variants_fail_preflight_with_identity() {
    let s = scratch("r257d-scratch");
    let d = |rel: &str| s.join(rel).display().to_string();
    let cases: Vec<(&str, String)> = vec![
        // re-check c's WA-1 and MF-3 and the rest of its table
        ("c-nobuiltininc", "exec \"$REAL\" -nobuiltininc \"$@\"".into()),
        ("c-resource-dir", format!("exec \"$REAL\" -resource-dir '{}' \"$@\"", d("res"))),
        ("c-cfg-nobuiltininc", format!("exec \"$REAL\" --config='{}' \"$@\"", d("cfg/nobuiltininc.cfg"))),
        ("c-cfg-resdir", format!("exec \"$REAL\" --config='{}' \"$@\"", d("cfg/resdir.cfg"))),
        ("c-cpath-relative", "CPATH=zz_r257d_rel exec \"$REAL\" \"$@\"".into()),
        ("c-cplus-relative", "CPLUS_INCLUDE_PATH=zz_r257d_rel exec \"$REAL\" \"$@\"".into()),
        ("c-cpath-abs", format!("CPATH='{}' exec \"$REAL\" \"$@\"", d("inc"))),
        ("c-cpath-empty-entry", "CPATH=: exec \"$REAL\" \"$@\"".into()),
        ("c-nostdinc", "exec \"$REAL\" -nostdinc \"$@\"".into()),
        // Q3 list
        ("isystem", format!("exec \"$REAL\" -isystem '{}' \"$@\"", d("inc"))),
        ("idirafter", format!("exec \"$REAL\" -idirafter '{}' \"$@\"", d("inc"))),
        (
            "iprefix-iwithprefix",
            format!("exec \"$REAL\" -iprefix '{}/' -iwithprefix sub \"$@\"", d("pfx")),
        ),
        ("nostdincxx", "exec \"$REAL\" -nostdinc++ \"$@\"".into()),
        ("stdlib-libcxx", "exec \"$REAL\" -stdlib=libc++ \"$@\"".into()),
        ("gcc-toolchain", format!("exec \"$REAL\" --gcc-toolchain='{}' \"$@\"", d("gcc-empty"))),
        ("sysroot", format!("exec \"$REAL\" --sysroot='{}' \"$@\"", d("sr"))),
        ("target-x86", "exec \"$REAL\" -target x86_64-linux-gnu \"$@\"".into()),
        ("define", "exec \"$REAL\" -DZZ_R257D=1 \"$@\"".into()),
        ("undef", "exec \"$REAL\" -U__GNUC__ \"$@\"".into()),
        ("include", format!("exec \"$REAL\" -include '{}' \"$@\"", d("pre.h"))),
        ("cfg-isystem", format!("exec \"$REAL\" --config='{}' \"$@\"", d("cfg/isystem.cfg"))),
        ("cfg-define", format!("exec \"$REAL\" --config='{}' \"$@\"", d("cfg/define.cfg"))),
        ("objcplus-abs", format!("OBJCPLUS_INCLUDE_PATH='{}' exec \"$REAL\" \"$@\"", d("inc"))),
        ("c-include-abs", format!("C_INCLUDE_PATH='{}' exec \"$REAL\" \"$@\"", d("inc"))),
        ("ccc-override", "CCC_OVERRIDE_OPTIONS='# +-DZZ_CCC=1' exec \"$REAL\" \"$@\"".into()),
        // a wrapper that drops `--no-default-config` and restores a default
        // config read (the D1 flag removed by the program itself)
        (
            "strip-no-default-config",
            "shift; exec \"$REAL\" \"$@\"".into(),
        ),
    ];
    let mut wrong = Vec::new();
    for (tag, body) in &cases {
        let (ok, text) = preflight_with_wrapper_body(&format!("r257d-{tag}"), body);
        let id = text.contains(IDENTITY);
        eprintln!(
            "CASE {tag}: preflight {} identity={id} | {}",
            if ok { "OK" } else { "FAIL" },
            first_fail(&text)
        );
        if ok || !id {
            wrong.push(*tag);
        }
    }
    assert!(wrong.is_empty(), "variants passing or failing without identity: {wrong:?}");
}

/// Q3: the include variables and `CCC_OVERRIDE_OPTIONS` in the GATE
/// environment itself (not via a wrapper). D1 says preflight does not refuse
/// them and they cannot reach the oracle. So preflight must pass and print the
/// same host line as the control.
#[test]
fn zz_review257d_gate_env_include_vars_do_not_change_preflight() {
    let s = scratch("r257d-genv");
    let inc = s.join("inc").display().to_string();
    let (ok0, base) = run_preflight(&real_host_step_env());
    assert!(ok0, "{base}");
    let base_host = base.lines().find(|l| l.starts_with("host:")).unwrap_or("").to_owned();
    let cases: Vec<(&str, &str, String)> = vec![
        ("cpath-abs", "CPATH", inc.clone()),
        ("cpath-rel", "CPATH", "zz_rel".into()),
        ("cpath-empty", "CPATH", String::new()),
        ("cpath-colon", "CPATH", ":".into()),
        ("c-inc-abs", "C_INCLUDE_PATH", inc.clone()),
        ("cplus-abs", "CPLUS_INCLUDE_PATH", inc.clone()),
        ("cplus-rel", "CPLUS_INCLUDE_PATH", "zz_rel".into()),
        ("objcplus-abs", "OBJCPLUS_INCLUDE_PATH", inc.clone()),
        ("ccc", "CCC_OVERRIDE_OPTIONS", "# +-nobuiltininc".into()),
        ("kiln-res", "KILN_RESOURCE_DIR", s.join("res").display().to_string()),
    ];
    let mut wrong = Vec::new();
    for (tag, k, v) in &cases {
        let mut env = real_host_step_env();
        env.set_gate_var(*k, v.as_str());
        let (ok, text) = run_preflight(&env);
        let host = text.lines().find(|l| l.starts_with("host:")).unwrap_or("").to_owned();
        eprintln!(
            "CASE gate-env {tag}: preflight {} same_host_line={} | {}",
            if ok { "OK" } else { "FAIL" },
            host == base_host,
            first_fail(&text)
        );
        if !ok && *k != "KILN_RESOURCE_DIR" {
            wrong.push(*tag);
        }
    }
    assert!(wrong.is_empty(), "gate-env variables changed preflight: {wrong:?}");
}

/// Q3: not the file. A copy of the real driver, and a symbolic link to the
/// real driver whose own directory holds a `clang++.cfg` and `clang++-19.cfg`
/// (the config files clang would read next to the link name; the oracle must
/// read none).
#[test]
fn zz_review257d_copy_fails_symlink_with_adjacent_cfg_passes() {
    let env0 = real_host_step_env();
    let real = std::fs::canonicalize(real_clang(&env0)).unwrap();

    let f = Fixture::empty("r257d-copy");
    std::fs::create_dir_all(f.path("bin")).unwrap();
    std::fs::copy(&real, f.path("bin/clang++-19")).unwrap();
    let mut env = real_host_step_env();
    prepend_path(&mut env, &f.path("bin"));
    let (ok, text) = run_preflight(&env);
    eprintln!("CASE copy: preflight {} | {}", if ok { "OK" } else { "FAIL" }, first_fail(&text));
    assert!(!ok && text.contains(IDENTITY), "copy must fail with identity:\n{text}");

    let g = Fixture::empty("r257d-link-cfg");
    std::fs::create_dir_all(g.path("bin")).unwrap();
    std::os::unix::fs::symlink(&real, g.path("bin/clang++-19")).unwrap();
    std::fs::write(g.path("bin/clang++.cfg"), "-nobuiltininc\n").unwrap();
    std::fs::write(g.path("bin/clang++-19.cfg"), "-nobuiltininc\n").unwrap();
    std::fs::write(g.path("bin/clang.cfg"), "-nobuiltininc\n").unwrap();
    let mut env = real_host_step_env();
    prepend_path(&mut env, &g.path("bin"));
    let (ok, text) = run_preflight(&env);
    eprintln!(
        "CASE symlink+adjacent cfg: preflight {} | {}",
        if ok { "OK" } else { "FAIL" },
        first_fail(&text)
    );
    // The oracle (through clang_command) must accept <stddef.h> here.
    let tmp = g.path("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::write(g.path("t.cpp"), "#include <stddef.h>\nsize_t x;\n").unwrap();
    let out = xtask::transform::oracles::clang_command(
        &g.path("bin/clang++-19"),
        &["t.cpp"],
        g.root(),
        &tmp,
        None,
    )
    .output()
    .unwrap();
    let plain = std::process::Command::new(g.path("bin/clang++-19"))
        .args(["-fsyntax-only", "t.cpp"])
        .current_dir(g.root())
        .output()
        .unwrap();
    eprintln!(
        "CASE symlink+adjacent cfg: oracle accepts={} plain(link, default config) accepts={}",
        out.status.success(),
        plain.status.success()
    );
    assert!(ok && out.status.success(), "symlink to the real driver must pass, oracle unchanged");
}

/// Q4: the `-v` parser fails closed, naming the cause. A wrapper rewrites the
/// real driver's stderr. Identity fires too (it is a wrapper); the probe
/// checks the parse message is ALSO there.
#[test]
fn zz_review257d_v_output_shapes_fail_closed() {
    let cases: Vec<(&str, &str)> = vec![
        (
            "framework",
            "\"$REAL\" \"$@\" 2>&1 >/dev/null | sed 's|^ \\(/usr/include\\)$| \\1 (framework directory)|' >&2",
        ),
        ("tab-indent", "\"$REAL\" \"$@\" 2>&1 >/dev/null | sed 's|^ /|\t/|' >&2"),
        ("two-space", "\"$REAL\" \"$@\" 2>&1 >/dev/null | sed 's|^ /|  /|' >&2"),
        ("no-end", "\"$REAL\" \"$@\" 2>&1 >/dev/null | grep -v '^End of search list' >&2"),
        (
            "extra-angled-start",
            "\"$REAL\" \"$@\" 2>&1 >/dev/null | sed 's|^End of search list.|#include <...> search starts here:\\n /zz\\nEnd of search list.|' >&2",
        ),
    ];
    let mut wrong = Vec::new();
    for (tag, body) in &cases {
        let (ok, text) = preflight_with_wrapper_body(&format!("r257d-v-{tag}"), body);
        let parse = text.contains("could not be probed or parsed");
        eprintln!(
            "CASE -v {tag}: preflight {} parse_msg={parse} | {}",
            if ok { "OK" } else { "FAIL" },
            first_fail(&text)
        );
        if ok || !parse {
            wrong.push(*tag);
        }
    }
    assert!(wrong.is_empty(), "-v shapes not failing closed with a parse message: {wrong:?}");
}

/// Q4: a `clang++-19` that is present but fails the `-v` probe (it answers
/// `--version`). Preflight must fail and name that cause, not "missing".
#[test]
fn zz_review257d_present_but_failing_oracle_names_the_cause() {
    let body = "for a in \"$@\"; do [ \"$a\" = --version ] && exec \"$REAL\" --version; done\necho 'zz: refusing' >&2\nexit 1\n";
    let (ok, text) = preflight_with_wrapper_body("r257d-failing", body);
    eprintln!("CASE failing oracle: preflight {} | {}", if ok { "OK" } else { "FAIL" }, first_fail(&text));
    assert!(!ok);
    assert!(
        !text.contains("missing `clang++-19` on PATH"),
        "a present clang++-19 that fails its probe is reported as missing:\n{text}"
    );
}

/// Q4: no `clang++-19` on PATH at all (a PATH of symlinks to /usr/bin minus
/// every clang++*). Must fail naming `clang++-19`.
#[test]
fn zz_review257d_missing_clangxx19_fails() {
    let f = Fixture::empty("r257d-noclang");
    let bin = f.path("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let mut env = real_host_step_env();
    let path = gate_lookup(&env, "PATH").unwrap();
    let mut dirs: Vec<PathBuf> = Vec::new();
    for d in std::env::split_paths(&path) {
        let has = d.join("clang++-19").exists() || d.join("clang++").exists();
        if !has {
            dirs.push(d);
            continue;
        }
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let name = e.file_name();
            let n = name.to_string_lossy();
            if n.starts_with("clang++") || bin.join(&name).exists() {
                continue;
            }
            let _ = std::os::unix::fs::symlink(e.path(), bin.join(&name));
        }
    }
    dirs.insert(0, bin.clone());
    env.set_gate_var("PATH", std::env::join_paths(dirs).unwrap());
    let (ok, text) = run_preflight(&env);
    eprintln!("CASE no clang++-19: preflight {} | {}", if ok { "OK" } else { "FAIL" }, first_fail(&text));
    assert!(!ok && text.contains("missing `clang++-19`"), "{text}");
}

/// Q4: Kiln's lookup-log probe fails (its scratch root cannot be made).
/// Preflight must fail naming the Kiln query.
#[test]
fn zz_review257d_kiln_probe_failure_fails_closed() {
    let f = Fixture::empty("r257d-kprobe");
    f.write("not_a_dir", "x");
    let mut env = real_host_step_env();
    env.set_gate_var("SLIP_TEST_ROOT", f.path("not_a_dir/sub"));
    env.set_gate_var("TMPDIR", f.path("not_a_dir/sub"));
    let (ok, text) = run_preflight(&env);
    eprintln!("CASE kiln probe failure: preflight {} | {}", if ok { "OK" } else { "FAIL" }, first_fail(&text));
    assert!(!ok && text.contains("Kiln toolchain"), "{text}");
}

/// Q3, Kiln's side through PATH (the one channel the gate passes): an
/// `llvm-config` first on PATH naming a fake LLVM 19 prefix whose
/// `bin/clang++` links to the real driver and whose `include` links to the
/// real LLVM's `include`, but whose `include/c++/v1` is reached through
/// ANOTHER symlinked directory level. Identity and lists pass; that is right
/// only if Kiln's libc++ headers are clang's (same real files).
#[test]
fn zz_review257d_kiln_llvm_via_llvm_config_on_path() {
    let env0 = real_host_step_env();
    let real = std::fs::canonicalize(real_clang(&env0)).unwrap();
    let llvm = real.parent().unwrap().parent().unwrap().to_path_buf();
    let f = Fixture::empty("r257d-llvmcfg");
    let p = f.path("llvm-19");
    std::fs::create_dir_all(p.join("bin")).unwrap();
    std::fs::create_dir_all(p.join("lib/clang/19")).unwrap();
    for t in ["opt", "llc"] {
        write_script(&f, &format!("llvm-19/bin/{t}"), "exit 0\n");
    }
    write_script(&f, "llvm-19/bin/llvm-config", "echo 19.1.7\n");
    std::os::unix::fs::symlink(&real, p.join("bin/clang++")).unwrap();
    std::os::unix::fs::symlink(llvm.join("include"), p.join("include")).unwrap();
    let mut env = real_host_step_env();
    prepend_path(&mut env, &p.join("bin"));
    let (ok, text) = run_preflight(&env);
    let host = text.lines().find(|l| l.starts_with("host:")).unwrap_or("").to_owned();
    eprintln!(
        "CASE llvm-config fake prefix (include -> real): preflight {} kiln.llvm_dir in host: {} | {}",
        if ok { "OK" } else { "FAIL" },
        host.contains(&p.display().to_string()),
        first_fail(&text)
    );

    // Same, but the fake prefix has its own include/c++/v1 copy-free tree: a
    // directory whose `v1` links to the real `c++/v1`.
    let g = Fixture::empty("r257d-llvmcfg2");
    let q = g.path("llvm-19");
    std::fs::create_dir_all(q.join("bin")).unwrap();
    std::fs::create_dir_all(q.join("lib/clang/19")).unwrap();
    std::fs::create_dir_all(q.join("include/c++")).unwrap();
    for t in ["opt", "llc"] {
        write_script(&g, &format!("llvm-19/bin/{t}"), "exit 0\n");
    }
    write_script(&g, "llvm-19/bin/llvm-config", "echo 19.1.7\n");
    std::os::unix::fs::symlink(&real, q.join("bin/clang++")).unwrap();
    std::os::unix::fs::symlink(llvm.join("include/c++/v1"), q.join("include/c++/v1")).unwrap();
    let mut env = real_host_step_env();
    prepend_path(&mut env, &q.join("bin"));
    let (ok2, text2) = run_preflight(&env);
    eprintln!(
        "CASE llvm-config fake prefix (c++/v1 -> real): preflight {} | {}",
        if ok2 { "OK" } else { "FAIL" },
        first_fail(&text2)
    );
}

/// FU (WP-275 fan-out): `ci --step clang-lint` alone runs the oracle with no
/// identity check. A wrapper (`-DZZ_R257D=1`) first on PATH: the step SHOULD
/// refuse a non-identified oracle; today it prints `clang-lint: ok`.
#[test]
fn zz_review257d_step_clang_lint_alone_skips_identity() {
    let f = Fixture::empty("r257d-lint-step");
    let mut env = real_host_step_env();
    let real = real_clang(&env);
    write_script(&f, "bin/clang++-19", &format!("exec '{}' -DZZ_R257D=1 \"$@\"\n", real.display()));
    prepend_path(&mut env, &f.path("bin"));
    let cargo = env.cargo();
    let opts = Options { steps: vec!["clang-lint"], keep_going: false, ..Options::default() };
    let mut out = Vec::new();
    let ok =
        ci::run(&opts, repo_root(), &cargo, Path::new(env!("CARGO_BIN_EXE_xtask")), &env, &mut out);
    let text = String::from_utf8(out).unwrap();
    eprintln!(
        "CASE --step clang-lint with wrapper: {} | {}",
        if ok { "OK" } else { "FAIL" },
        text.lines().filter(|l| l.starts_with("clang") || l.contains("ci:")).collect::<Vec<_>>().join(" || ")
    );
    assert!(!ok, "--step clang-lint passed with a non-identified oracle:\n{text}");
}
