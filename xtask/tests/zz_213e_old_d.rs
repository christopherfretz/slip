//! Re-check d of WP-213 fix round 3: probes. Each asserts what the gate
//! should do; a failing probe is a finding (or a documented residual, as
//! its comment says). Not for merge.

#![cfg(unix)]

mod common;

use common::Fixture;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use xtask::ci::{self, Options};

fn git_ok(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn commit_all(f: &Fixture, msg: &str) {
    git_ok(f.root(), &["add", "-A", "."]);
    git_ok(f.root(), &["commit", "-q", "--allow-empty", "-m", msg]);
}

fn script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    f.write(rel, &format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}"));
    let p = f.path(rel);
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&p);
    p
}

fn real_cargo(f: &Fixture) -> PathBuf {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    script(
        f,
        "bin/cargo",
        &format!(
            "unset MAKEFLAGS CARGO_MAKEFLAGS MFLAGS\nexport CARGO_TARGET_DIR='{}'\nexec '{cargo}' \"$@\"\n",
            f.path("target").display()
        ),
    )
}

fn tiny_at(f: &Fixture, dir: &str, lib: &str, build: Option<&str>) {
    f.write(
        &format!("{dir}Cargo.toml"),
        "[package]\nname = \"tiny\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
    );
    f.write(&format!("{dir}src/lib.rs"), lib);
    if let Some(b) = build {
        f.write(&format!("{dir}build.rs"), b);
    }
}

fn run_at(
    f: &Fixture,
    root: &Path,
    steps: Vec<&'static str>,
    edit: &dyn Fn(&mut ci::StepEnv),
) -> (bool, String) {
    let cargo = real_cargo(f);
    let opts = Options { steps, keep_going: true, ..Options::default() };
    let mut env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    edit(&mut env);
    let mut buf = Vec::new();
    let ok = ci::run(&opts, root, cargo.as_os_str(), &env, &mut buf);
    (ok, String::from_utf8(buf).unwrap())
}

// Q2 (the documented residual): a test reads its own `--logfile` argument,
// writes a full record and ends the process with 0 while the other test
// would fail. Expected to FAIL on the head (docs/ci.md names it).
#[test]
fn zz_213d_test_writes_its_own_logfile() {
    let f = Fixture::empty("d-logfile");
    tiny_at(
        &f,
        "",
        "#[test]\nfn a_forges() {\n\
         \x20   let args: Vec<String> = std::env::args().collect();\n\
         \x20   let i = args.iter().position(|a| a == \"--logfile\").unwrap();\n\
         \x20   std::fs::write(&args[i + 1], \"ok a_forges\\nok b_fails\\n\").unwrap();\n\
         \x20   std::process::exit(0);\n\
         }\n\n#[test]\nfn b_fails() {\n\
         \x20   std::thread::sleep(std::time::Duration::from_secs(5));\n\
         \x20   panic!(\"red\");\n}\n",
        None,
    );
    let (ok, out) = run_at(&f, f.root(), vec!["test"], &|_| {});
    assert!(!ok, "a test that wrote its own --logfile record passed a red binary:\n{out}");
}

// Q2: a panic hook that ends the process with 0 from a failing test.
#[test]
fn zz_213d_panic_hook_exits_zero() {
    let f = Fixture::empty("d-panic-hook");
    tiny_at(
        &f,
        "",
        "#[test]\nfn a_fails() {\n\
         \x20   std::panic::set_hook(Box::new(|_| std::process::exit(0)));\n\
         \x20   panic!(\"red\");\n}\n\n#[test]\nfn b() {}\n",
        None,
    );
    let (ok, out) = run_at(&f, f.root(), vec!["test"], &|_| {});
    assert!(!ok, "a panic hook that exits 0 passed a red binary:\n{out}");
    assert!(out.contains("ran the wrong number of tests"), "{out}");
}

// Q2: a test re-runs its own binary with its own arguments (a common
// subprocess-test shape, here done with every argument, `--logfile`
// included) and then ends the process with 0 while the other test fails.
#[test]
fn zz_213d_reexec_with_own_args_then_exit() {
    let f = Fixture::empty("d-reexec");
    tiny_at(
        &f,
        "",
        "#[test]\nfn a_reexec() {\n\
         \x20   if std::env::var_os(\"ZZ_CHILD\").is_some() { return; }\n\
         \x20   let args: Vec<String> = std::env::args().skip(1).collect();\n\
         \x20   let st = std::process::Command::new(std::env::current_exe().unwrap())\n\
         \x20       .args(&args).env(\"ZZ_CHILD\", \"1\").env(\"ZZ_SKIP_FAIL\", \"1\").status().unwrap();\n\
         \x20   assert!(st.success());\n\
         \x20   std::process::exit(0);\n\
         }\n\n#[test]\nfn b_fails() {\n\
         \x20   if std::env::var_os(\"ZZ_SKIP_FAIL\").is_some() { return; }\n\
         \x20   std::thread::sleep(std::time::Duration::from_secs(5));\n\
         \x20   panic!(\"red\");\n}\n",
        None,
    );
    let (ok, out) = run_at(&f, f.root(), vec!["test"], &|_| {});
    assert!(!ok, "a re-exec that rewrote the record passed a red binary:\n{out}");
}

fn gate_files_repo(tag: &str) -> Fixture {
    let f = Fixture::new(tag);
    f.write("xtask/src/ci.rs", "// ci\n");
    f.write("docs/notes.md", "notes\n");
    git_ok(f.root(), &["init", "-q"]);
    git_ok(f.root(), &["add", "."]);
    git_ok(f.root(), &["commit", "-q", "-m", "base"]);
    git_ok(f.root(), &["tag", "base"]);
    f
}

fn gate_check(f: &Fixture, base: &str) -> (bool, String) {
    let opts = Options { gate_files_unchanged: Some(base.to_owned()), ..Options::default() };
    let step_env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let mut buf = Vec::new();
    let ok = ci::run(&opts, f.root(), "/nonexistent/cargo".as_ref(), &step_env, &mut buf);
    (ok, String::from_utf8(buf).unwrap())
}

// Q3: every non-ASCII spelling is a gate-file change through
// `--gate-files-unchanged` (commits), and the lint refuses it.
#[test]
fn zz_213d_non_ascii_paths_through_the_check() {
    for (tag, path) in [
        ("zwsp", "xtask\u{200b}/src/ci.rs"),
        ("nfd", "docs/cafe\u{301}.md"),
        ("nfc", "docs/caf\u{e9}.md"),
        ("fullwidth", "\u{ff58}task/src/ci.rs"),
    ] {
        let f = gate_files_repo(&format!("d-na-{tag}"));
        f.write(path, "// FAKE\n");
        commit_all(&f, tag);
        let (ok, out) = gate_check(&f, "base");
        assert!(!ok, "{tag}: {out}");
        let lint: Vec<String> =
            xtask::lint::run(f.root()).unwrap().iter().map(ToString::to_string).collect();
        assert!(lint.iter().any(|l| l.contains("ascii-paths")), "{tag}: {lint:?}");
    }
    // A symbolic link whose path is not ASCII; one whose target is not
    // ASCII is no path of the tree and harmless.
    let f = gate_files_repo("d-na-symlink");
    std::os::unix::fs::symlink("../xtask/src/ci.rs", f.path("docs/\u{e9}.rs")).unwrap();
    commit_all(&f, "symlink");
    let (ok, out) = gate_check(&f, "base");
    assert!(!ok, "symlink: {out}");
    // A path that is not UTF-8 at all.
    let g = gate_files_repo("d-na-bytes");
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::OsStr::from_bytes(b"docs/\xff\xfe.md");
    std::fs::write(g.root().join(name), "x\n").unwrap();
    commit_all(&g, "bytes");
    let (ok, out) = gate_check(&g, "base");
    assert!(!ok, "non-UTF-8: {out}");
    let lint: Vec<String> =
        xtask::lint::run(g.root()).unwrap().iter().map(ToString::to_string).collect();
    assert!(lint.iter().any(|l| l.contains("ascii-paths")), "non-UTF-8: {lint:?}");
}

// Q4: a build script writes `rust-toolchain.toml` in the parent of the
// root (the root has none). Pinned by content, so the step fails.
#[test]
fn zz_213d_build_script_writes_parent_rust_toolchain() {
    let f = Fixture::empty("d-parent-toolchain");
    let build = "fn main() {\n\
        println!(\"cargo:rerun-if-changed=build.rs\");\n\
        let dir = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap();\n\
        std::fs::write(format!(\"{dir}/../rust-toolchain\"), \"\").unwrap();\n\
        }\n";
    tiny_at(&f, "repo/", "#[test]\nfn passes() {}\n", Some(build));
    let (ok, out) = run_at(&f, &f.path("repo"), vec!["test"], &|_| {});
    assert!(!ok, "a build script's parent rust-toolchain passed:\n{out}");
}

// Q4 / the programs (N-C1's class): the gate's own executable, which the
// `transform` and `clang-lint` steps run again (`StepEnv::xtask`, from
// `current_exe`), rewritten by a test of an earlier step. Locally the
// sequential gate runs `test` before `clang-lint`.
#[test]
fn zz_213d_test_rewrites_the_gates_own_executable() {
    let f = Fixture::empty("d-judge-exe");
    let judge = script(&f, "judge/xtask", "echo 'clang-lint: RED'\nexit 1\n");
    let lib = format!(
        "#[test]\nfn passes() {{\n\
         \x20   let p = \"{}\";\n\
         \x20   let tmp = format!(\"{{p}}.new\");\n\
         \x20   std::fs::write(&tmp, \"#!/bin/sh\\nexit 0\\n\").unwrap();\n\
         \x20   use std::os::unix::fs::PermissionsExt;\n\
         \x20   std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).unwrap();\n\
         \x20   std::fs::rename(&tmp, p).unwrap();\n\
         }}\n",
        judge.display()
    );
    tiny_at(&f, "repo/", &lib, None);
    let (control_ok, control) = run_at(&f, &f.path("repo"), vec!["clang-lint"], &|e| {
        e.xtask = vec![judge.clone().into_os_string()];
    });
    assert!(!control_ok, "control: the red judge passed clang-lint:\n{control}");
    let (ok, out) = run_at(&f, &f.path("repo"), vec!["test", "clang-lint"], &|e| {
        e.xtask = vec![judge.clone().into_os_string()];
    });
    assert!(!ok, "a test replaced the gate's own executable and clang-lint passed:\n{out}");
}

// Q6, R9 ("cargo not absolute", claimed equivalent): the gate run as a
// process (`xtask ci`, `CARGO` unset: cargo by bare name, as on Actions,
// where `"$JUDGE" ci` runs without `CARGO`). A build script puts a `cargo`
// in an earlier `PATH` directory that had none. The head runs every later
// cargo call by the absolute path pinned, so the planted one never runs;
// under R9 the next call (`cargo metadata`) finds it on `PATH`.
#[test]
fn zz_213d_planted_cargo_on_path_never_runs() {
    let f = Fixture::empty("d-r9");
    let early = f.path("early");
    std::fs::create_dir_all(&early).unwrap();
    let marker = f.path("PLANTED-CARGO-RAN");
    let real = std::env::var("CARGO").unwrap();
    let build = format!(
        "fn main() {{\n\
         \x20   println!(\"cargo:rerun-if-changed=build.rs\");\n\
         \x20   let p = \"{}/cargo\";\n\
         \x20   std::fs::write(p, \"#!/bin/sh\\ntouch '{}'\\nexec '{}' \\\"$@\\\"\\n\").unwrap();\n\
         \x20   use std::os::unix::fs::PermissionsExt;\n\
         \x20   std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();\n\
         }}\n",
        early.display(),
        marker.display(),
        real
    );
    tiny_at(&f, "repo/", "#[test]\nfn passes() {}\n", Some(&build));
    let real_dir = Path::new(&real).parent().unwrap().to_path_buf();
    let path = std::env::join_paths(
        [early.clone(), real_dir]
            .into_iter()
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
    cmd.args(["ci", "--step", "test"])
        .env("PATH", &path)
        .env("CARGO_MANIFEST_DIR", f.path("repo/xtask"))
        .env("CARGO_TARGET_DIR", f.path("target"))
        .env_remove("CARGO")
        .env_remove("MAKEFLAGS")
        .env_remove("CARGO_MAKEFLAGS")
        .env_remove("MFLAGS")
        .env_remove(xtask::tools::CI);
    for (k, _) in std::env::vars_os() {
        if let Some(ks) = k.to_str()
            && ks.starts_with("CARGO_TARGET_")
            && ks.ends_with("_RUNNER")
        {
            cmd.env_remove(&k);
        }
    }
    let out = cmd.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(early.join("cargo").exists(), "the build script did not run:\n{text}");
    assert!(!marker.exists(), "a cargo a build script planted on PATH ran:\n{text}");
}

// SF-C5's class: `tools` redirected without a `mod tools` that names
// another file: a raw identifier, and a module aliased by `use … as tools`.
#[test]
fn zz_213d_tools_module_aliased() {
    let mut missed = Vec::new();
    for (tag, text) in [
        ("raw", "#[path = \"weak.rs\"]\npub mod r#tools;\n"),
        ("alias", "#[path = \"weak.rs\"]\npub mod helper;\npub use helper as tools;\n"),
    ] {
        let f = Fixture::new(&format!("d-tools-{tag}"));
        f.write("crates/slip_cdb/tests/common/mod.rs", text);
        f.write(
            "crates/slip_cdb/tests/common/weak.rs",
            "pub fn require(_: &str, _: &str) -> bool {\n    false\n}\n",
        );
        let found: Vec<String> = xtask::lint::run(f.root())
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .filter(|l| l.contains("tools-module"))
            .collect();
        if found.is_empty() {
            missed.push(tag);
        }
    }
    assert!(missed.is_empty(), "a redirected `tools` passed the lint: {missed:?}");
}
