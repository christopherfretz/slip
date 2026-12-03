//! Re-check b of WP-257 FR1 (2026-12-03). Each test states the behaviour the
//! gate SHOULD have; a failing test is a finding (or a follow-up, as the
//! re-check report ranks it).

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

fn write_fake_cargo(f: &Fixture, rel: &str, cfg: &str) -> PathBuf {
    let path = f.path(rel);
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_fake-cargo"), &path).unwrap();
    let mut cfg_path = path.as_os_str().to_os_string();
    cfg_path.push(".cfg");
    std::fs::write(PathBuf::from(cfg_path), cfg).unwrap();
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

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// A fake host whose `clang++-19` prints `default` as its default C++ dirs
/// (before `/usr/include`), and whose Kiln reports `kiln_libstdcxx`.
fn fake_default_list_failures(tag: &str, default: &[&Path], kiln_libstdcxx: &[&Path]) -> Vec<String> {
    fake_list_failures(tag, default, kiln_libstdcxx, None, "default C++")
}

/// As above; `libcxx_lists` = (oracle `-stdlib=libc++` dirs, Kiln libc++
/// dirs, the last being the base) replaces the single-directory lists.
fn fake_list_failures(
    tag: &str,
    default: &[&Path],
    kiln_libstdcxx: &[&Path],
    libcxx_lists: Option<(&[&Path], &[&Path])>,
    needle: &str,
) -> Vec<String> {
    let f = Fixture::empty(tag);
    let bin = f.path("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let gcc = f.path("gcc/aarch64-linux-gnu/14");
    std::fs::create_dir_all(&gcc).unwrap();
    let gcc = gcc.canonicalize().unwrap();
    let libcxx = f.path("llvm/include/c++/v1");
    std::fs::create_dir_all(&libcxx).unwrap();
    std::fs::write(libcxx.join("ranges"), "//\n").unwrap();
    let libcxx = libcxx.canonicalize().unwrap();
    let list = |dirs: &[&Path]| {
        dirs.iter().map(|d| format!(" {}\\n", d.display())).collect::<String>()
    };
    let arr = |dirs: &[&Path]| {
        dirs.iter()
            .map(|d| format!("\"{}\"", json_escape(&d.to_string_lossy())))
            .collect::<Vec<_>>()
            .join(",")
    };
    let one: [&Path; 1] = [libcxx.as_path()];
    let (oracle_lc, kiln_lc) = libcxx_lists.unwrap_or((&one, &one));
    let kiln_base = kiln_lc.last().unwrap();
    write_script(
        &f,
        "bin/clang++-19",
        &format!(
            "if [ \"$1\" = --version ]; then echo 'Debian clang version 19.1.7 (fake)'; exit 0; fi\n\
             if [ \"$1\" = -stdlib=libc++ ]; then\n\
               printf 'Selected GCC installation: {g}\\n#include <...> search starts here:\\n{olc} /usr/include\\nEnd of search list.\\n' >&2; exit 0\n\
             fi\n\
             if [ \"$1\" = -nostdinc++ ]; then\n\
               printf '#include <...> search starts here:\\n /usr/include\\nEnd of search list.\\n' >&2; exit 0\n\
             fi\n\
             printf 'Selected GCC installation: {g}\\n#include <...> search starts here:\\n{d} /usr/include\\nEnd of search list.\\n' >&2\n\
             exit 0\n",
            g = gcc.display(),
            olc = list(oracle_lc),
            d = list(default),
        ),
    );
    let res = f.path("res");
    std::fs::create_dir_all(&res).unwrap();
    let json = format!(
        r#"{{"target":"aarch64-unknown-linux-gnu","kiln_pin":"7445c40de","clang_compat":22,"default_stdlib":"libstdc++","llvm_dir":null,"llvm_major":null,"libcxx_include_base":"{lc}","libcxx_include_dirs":[{klc}],"gcc":{{"path":"{g}","triple":"aarch64-linux-gnu","version":"14"}},"libstdcxx_include_dirs":[{k}],"system_include_dirs":["/usr/include"],"resource_dir":"{r}"}}"#,
        lc = json_escape(&kiln_base.to_string_lossy()),
        klc = arr(kiln_lc),
        g = json_escape(&gcc.to_string_lossy()),
        k = arr(kiln_libstdcxx),
        r = json_escape(&res.to_string_lossy()),
    );
    f.write("tc.json", &json);
    let cargo = write_fake_cargo(
        &f,
        "cargo",
        &format!("slip_toolchain_json={}\n", f.path("tc.json").display()),
    );
    let mut env = ci::StepEnv::isolated(Some(bin.as_os_str().to_os_string()));
    env.test_root = Some(f.root().to_path_buf());
    let info = ci::probe_host_with_cargo(f.root(), cargo.as_os_str(), &env);
    ci::check_preflight(&info, &env)
        .into_iter()
        .filter(|m| m.contains(needle))
        .collect()
}

/// Q2: the default C++ list is compared whole and in order: the same dirs in
/// another order, an extra dir, or a missing dir each fail; the same list
/// passes. Kills an order-insensitive (sorted / set) comparison.
#[test]
fn zz_review257b_default_cxx_list_is_compared_whole_and_in_order() {
    let base = Fixture::empty("r257b-dirs");
    let a = base.path("c++/14");
    let b = base.path("aarch64-linux-gnu/c++/14");
    let c = base.path("c++/14/backward");
    for d in [&a, &b, &c] {
        std::fs::create_dir_all(d).unwrap();
    }
    let (a, b, c) =
        (a.canonicalize().unwrap(), b.canonicalize().unwrap(), c.canonicalize().unwrap());
    let same = fake_default_list_failures("r257b-same", &[&a, &b, &c], &[&a, &b, &c]);
    assert!(same.is_empty(), "control: same list must pass: {same:?}");
    let swapped = fake_default_list_failures("r257b-order", &[&b, &a, &c], &[&a, &b, &c]);
    assert!(!swapped.is_empty(), "a different order must fail preflight");
    let extra = fake_default_list_failures("r257b-extra", &[&a, &b, &c], &[&a, &b]);
    assert!(!extra.is_empty(), "an extra oracle dir must fail preflight");
    let missing = fake_default_list_failures("r257b-missing", &[&a, &b], &[&a, &b, &c]);
    assert!(!missing.is_empty(), "a missing oracle dir must fail preflight");
}

/// Variant (class: the gate describes a toolchain other than the one the
/// transform uses): a `clang++-19` wrapper adding `-idirafter <dir>` puts a
/// directory on the oracle's `<...>` search list AFTER the C++ library, which
/// Kiln does not search. The default-list diff only looks at the part before
/// the `-nostdinc++` baseline, so preflight passes, yet the oracle compiles
/// `#include <only_in_oracle.h>` and Slip cannot.
#[test]
fn zz_review257b_oracle_idirafter_fails_preflight() {
    let f = Fixture::empty("r257b-idirafter");
    let extra = f.path("after");
    std::fs::create_dir_all(&extra).unwrap();
    std::fs::write(extra.join("only_in_oracle.h"), "int only_in_oracle;\n").unwrap();
    let mut env = real_host_step_env();
    let real = find_on(&gate_lookup(&env, "PATH").unwrap(), "clang++-19");
    let wrapper = write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -idirafter '{}' \"$@\"\n", real.display(), extra.display()),
    );
    // The wrapper really changes the oracle's verdict.
    f.write("t.cpp", "#include <only_in_oracle.h>\nint main() { return only_in_oracle; }\n");
    let ran = std::process::Command::new(&wrapper)
        .args(["-fsyntax-only", "t.cpp"])
        .current_dir(f.root())
        .output()
        .unwrap();
    assert!(ran.status.success(), "wrapper oracle accepts the TU: {ran:?}");
    let plain = std::process::Command::new(&real)
        .args(["-fsyntax-only", "t.cpp"])
        .current_dir(f.root())
        .output()
        .unwrap();
    assert!(!plain.status.success(), "plain clang rejects it");
    prepend_path(&mut env, &f.path("bin"));
    let (ok, text) = run_preflight(&env);
    assert!(!ok, "oracle searches a directory Kiln does not: preflight must fail:\n{text}");
}

/// Variant: a `clang++-19` wrapper adding `-iquote <dir>`: the quote list is
/// never parsed, so preflight passes while `#include "q.h"` resolves only in
/// the oracle.
#[test]
fn zz_review257b_oracle_iquote_fails_preflight() {
    let f = Fixture::empty("r257b-iquote");
    let extra = f.path("quote");
    std::fs::create_dir_all(&extra).unwrap();
    std::fs::write(extra.join("q.h"), "int q;\n").unwrap();
    let mut env = real_host_step_env();
    let real = find_on(&gate_lookup(&env, "PATH").unwrap(), "clang++-19");
    write_script(
        &f,
        "bin/clang++-19",
        &format!("exec '{}' -iquote '{}' \"$@\"\n", real.display(), extra.display()),
    );
    prepend_path(&mut env, &f.path("bin"));
    let (ok, text) = run_preflight(&env);
    assert!(!ok, "oracle searches a quote directory Kiln does not: preflight must fail:\n{text}");
}

/// Variant (cwd channel): the gate runs `slip toolchain --json` in the
/// repository root, the transform runs `slip` in each test's tree. With a
/// relative `PATH` entry the two select different LLVMs. This probe shows
/// the selection depends on the working directory, using the slip the gate
/// would build.
#[test]
fn zz_review257b_slip_toolchain_depends_on_cwd_with_relative_path() {
    let f = Fixture::empty("r257b-cwd");
    let env = real_host_step_env();
    let cargo = env.cargo();
    let built = xtask::test_runner::command_with_env(&cargo, &env.gate_env)
        .args(xtask::transform::BUILD_SLIP_ARGS)
        .current_dir(repo_root())
        .output()
        .unwrap();
    assert!(built.status.success());
    let slip =
        xtask::transform::slip_from_cargo_messages(&String::from_utf8(built.stdout).unwrap())
            .unwrap();
    // `a/rel/bin/llvm-config` (a fake LLVM 22) exists under cwd a/, not b/.
    let prefix = f.path("a/rel");
    std::fs::create_dir_all(prefix.join("lib/clang/22")).unwrap();
    std::fs::create_dir_all(prefix.join("include/c++/v1")).unwrap();
    std::fs::write(prefix.join("include/c++/v1/ranges"), "//\n").unwrap();
    let prefix = prefix.canonicalize().unwrap();
    for tool in ["opt", "llc", "clang++"] {
        write_script(&f, &format!("a/rel/bin/{tool}"), "exit 0\n");
    }
    write_script(
        &f,
        "a/rel/bin/llvm-config",
        &format!(
            "case \"$1\" in --version) echo 22.1.0;; --prefix) echo '{}';; *) exit 0;; esac\n",
            prefix.display()
        ),
    );
    std::fs::create_dir_all(f.path("b")).unwrap();
    let sys = gate_lookup(&env, "PATH").unwrap();
    let mut path = OsString::from("rel/bin:");
    path.push(&sys);
    let mut gate = env.gate_env.clone();
    gate.retain(|(k, _)| k != "PATH");
    gate.push((OsString::from("PATH"), path));
    let run_in = |cwd: &Path| {
        let out = xtask::test_runner::command_with_env(&slip, &gate)
            .args(["toolchain", "--json"])
            .current_dir(cwd)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        ci::parse_kiln_toolchain_json(&out.stdout).unwrap().llvm_dir
    };
    let in_a = run_in(&f.path("a"));
    let in_b = run_in(&f.path("b"));
    assert_eq!(in_a, in_b, "Kiln's LLVM selection depends on the working directory");
}

/// Q2 for the `-stdlib=libc++` list: the per-target dir and the base in the
/// other order must fail. Kills an order-insensitive libc++ comparison.
#[test]
fn zz_review257b_libcxx_list_is_compared_in_order() {
    let f = Fixture::empty("r257b-lcdirs");
    let pt = f.path("include/aarch64-unknown-linux-gnu/c++/v1");
    let base = f.path("include/c++/v1");
    std::fs::create_dir_all(&pt).unwrap();
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("ranges"), "//\n").unwrap();
    let (pt, base) = (pt.canonicalize().unwrap(), base.canonicalize().unwrap());
    let lstd = f.path("c++/14");
    std::fs::create_dir_all(&lstd).unwrap();
    let lstd = lstd.canonicalize().unwrap();
    let kiln: [&Path; 2] = [&pt, &base];
    let same = fake_list_failures("r257b-lc-same", &[&lstd], &[&lstd], Some((&kiln, &kiln)), "Kiln libc++ include base");
    assert!(same.is_empty(), "control: same libc++ list must pass: {same:?}");
    let swapped: [&Path; 2] = [&base, &pt];
    let got = fake_list_failures("r257b-lc-order", &[&lstd], &[&lstd], Some((&swapped, &kiln)), "Kiln libc++ include base");
    assert!(!got.is_empty(), "a different libc++ dir order must fail preflight");
}
