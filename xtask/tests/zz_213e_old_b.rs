//! Reviewer probes for WP-213 fix round 1 (review-213 b). Each test asserts
//! the fail-closed answer; a failing test is a finding. Tests named
//! `zz_213b_ok_*` assert behaviour that is right and record it.

#![cfg(unix)]

mod common;

use common::Fixture;
use std::path::Path;
use std::process::Command;
use xtask::ci::{self, Options};

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "T")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "T")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn git_out(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git").args(args).current_dir(root).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn repo(name: &str) -> Fixture {
    let f = Fixture::empty(name);
    f.write(".github/workflows/ci.yml", "name: ci\n");
    f.write(".cargo/config.toml", "[alias]\nxtask = \"run --quiet --package xtask --\"\n");
    f.write("rust-toolchain.toml", "[toolchain]\nchannel = \"1.95.0\"\n");
    f.write("xtask/ci-shards.toml", "[splits]\n[durations]\n");
    f.write("xtask/src/ci.rs", "// ci\n");
    f.write("crates/slip_model/src/lib.rs", "pub mod json;\n");
    f.write("crates/slip_model/src/json.rs", "// json\n");
    f.write("crates/slip_verify/src/lib.rs", "// verify\n");
    f.write("docs/a.md", "a\n");
    git(f.root(), &["init", "-q"]);
    git(f.root(), &["add", "."]);
    git(f.root(), &["commit", "-q", "-m", "base"]);
    git(f.root(), &["tag", "base"]);
    f
}

fn check(root: &Path, head: Option<&str>) -> (bool, String) {
    let opts = Options {
        gate_files_unchanged: Some("base".to_owned()),
        gate_head: head.map(str::to_owned),
        ..Options::default()
    };
    let env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let mut buf = Vec::new();
    let ok = ci::run(&opts, root, "/nonexistent/cargo".as_ref(), &env, &mut buf);
    (ok, String::from_utf8(buf).unwrap())
}

fn commit(f: &Fixture, msg: &str) {
    git(f.root(), &["add", "-A", "."]);
    git(f.root(), &["commit", "-q", "-m", msg]);
}

// ---- Q2: the --head commit diff --------------------------------------------

/// rustup reads a legacy `rust-toolchain` file before `rust-toolchain.toml`
/// ("both exist; using contents of rust-toolchain"): it moves rustc, clippy
/// and rustfmt, as `rust-toolchain.toml` (a gate file) does.
#[test]
fn zz_213b_legacy_rust_toolchain_file() {
    let f = repo("zz213b-legacy-toolchain");
    f.write("rust-toolchain", "1.80.0\n");
    commit(&f, "legacy toolchain");
    let (ok, out) = check(f.root(), None);
    assert!(!ok, "a legacy `rust-toolchain` override passed:\n{out}");
}

/// `.CARGO/config` is `.cargo/config` on a case-insensitive checkout (the
/// workspace volume of the development host is one), and cargo prefers
/// `.cargo/config` over `.cargo/config.toml` when both exist.
#[test]
fn zz_213b_case_variant_cargo_config() {
    let f = repo("zz213b-case-cargo");
    f.write(".CARGO/config", "[alias]\nxtask = \"version\"\n");
    commit(&f, "case");
    let (ok, out) = check(f.root(), None);
    assert!(!ok, "`.CARGO/config` (= .cargo/config on a case-insensitive checkout) passed:\n{out}");
}

/// A build script in a crate xtask depends on (slip_verify, or slip_model
/// outside json*) runs before xtask is compiled and can rewrite xtask's
/// sources on disk; neither crate is a gate file.
#[test]
fn zz_213b_build_script_in_xtask_dependency() {
    let f = repo("zz213b-build-rs");
    f.write("crates/slip_verify/build.rs", "fn main() {}\n");
    commit(&f, "build.rs");
    let (ok, out) = check(f.root(), None);
    assert!(!ok, "a build script in xtask's dependency closure passed:\n{out}");
}

/// The head is a merge commit whose first parent is not the base and whose
/// gate change comes from the second parent.
#[test]
fn zz_213b_ok_merge_commit_head() {
    let f = repo("zz213b-merge");
    let r = f.root();
    git(r, &["checkout", "-q", "-b", "side"]);
    f.write("xtask/src/ci.rs", "// ci changed on side\n");
    commit(&f, "side");
    git(r, &["checkout", "-q", "-b", "line", "base"]);
    f.write("docs/a.md", "b\n");
    commit(&f, "docs");
    git(r, &["merge", "-q", "--no-edit", "--no-ff", "side"]);
    let (ok, out) = check(r, None);
    assert!(!ok, "merge head carrying a gate change passed:\n{out}");
    // And a merge with no gate change passes.
    let g = repo("zz213b-merge-clean");
    let r = g.root();
    git(r, &["checkout", "-q", "-b", "side"]);
    g.write("docs/a.md", "side\n");
    commit(&g, "side");
    git(r, &["checkout", "-q", "-b", "line", "base"]);
    g.write("docs/b.md", "line\n");
    commit(&g, "line");
    git(r, &["merge", "-q", "--no-edit", "--no-ff", "side"]);
    let (ok, out) = check(r, None);
    assert!(ok, "clean merge head failed:\n{out}");
}

/// An orphan head (no common history with the base) is judged by its tree.
#[test]
fn zz_213b_ok_unrelated_history_head() {
    let f = repo("zz213b-orphan");
    let r = f.root();
    git(r, &["checkout", "-q", "--orphan", "o"]);
    f.write("docs/a.md", "orphan\n");
    commit(&f, "orphan same gate files");
    let (ok, out) = check(r, None);
    assert!(ok, "orphan with base's gate files failed:\n{out}");
    f.write(".cargo/config.toml", "[build]\nrustflags = [\"--cap-lints=allow\"]\n");
    commit(&f, "orphan changes .cargo");
    let (ok, out) = check(r, None);
    assert!(!ok, "orphan changing .cargo passed:\n{out}");
}

/// A head that is not in the clone (a shallow fetch) is an error.
#[test]
fn zz_213b_ok_missing_head_or_base_is_an_error() {
    let f = repo("zz213b-missing");
    let (ok, out) = check(f.root(), Some("0123456789abcdef0123456789abcdef01234567"));
    assert!(!ok && out.contains("error"), "{out}");
    let opts = Options {
        gate_files_unchanged: Some("origin/main".to_owned()),
        ..Options::default()
    };
    let env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let mut buf = Vec::new();
    let ok = ci::run(&opts, f.root(), "/nonexistent/cargo".as_ref(), &env, &mut buf);
    let out = String::from_utf8(buf).unwrap();
    assert!(!ok && out.contains("error"), "{out}");
}

/// A submodule pointer outside the set (kiln) is not a gate change (by
/// design); one inside it is.
#[test]
fn zz_213b_ok_submodule_pointers() {
    let f = repo("zz213b-sub");
    let r = f.root();
    let sha = git_out(r, &["rev-parse", "HEAD"]);
    git(r, &["update-index", "--add", "--cacheinfo", &format!("160000,{sha},kiln")]);
    git(r, &["commit", "-q", "-m", "kiln pointer"]);
    let (ok, out) = check(r, None);
    assert!(ok, "kiln pointer failed:\n{out}");
    git(r, &["update-index", "--add", "--cacheinfo", &format!("160000,{sha},xtask/vendor")]);
    git(r, &["commit", "-q", "-m", "pointer in set"]);
    let (ok, out) = check(r, None);
    assert!(!ok, "submodule in xtask/ passed:\n{out}");
}

/// A symlink outside the set pointing into it changes nothing the gate
/// reads; a symlink placed in the set is a change.
#[test]
fn zz_213b_ok_symlinks() {
    let f = repo("zz213b-symlink");
    let r = f.root();
    std::os::unix::fs::symlink("../xtask/src/ci.rs", r.join("docs/ci-link.rs")).unwrap();
    commit(&f, "link to set");
    let (ok, out) = check(r, None);
    assert!(ok, "link into the set failed:\n{out}");
    std::os::unix::fs::symlink("../../docs/a.md", r.join("xtask/src/evil.rs")).unwrap();
    commit(&f, "link in set");
    let (ok, out) = check(r, None);
    assert!(!ok, "a symlink in xtask/ passed:\n{out}");
}

// ---- Q3: lints -----------------------------------------------------------

fn lint(f: &Fixture) -> Vec<String> {
    xtask::lint::run(f.root()).unwrap().iter().map(ToString::to_string).collect()
}

fn test_target_violations(f: &Fixture) -> Vec<String> {
    lint(f).into_iter().filter(|l| l.contains("test-targets")).collect()
}

/// TOML's inline-table form of `[lib] test = false` (cargo: lib target
/// `"test": false`; `cargo test` skips the lib's tests).
#[test]
fn zz_213b_test_targets_inline_table() {
    let f = Fixture::new("zz213b-tt-inline");
    f.write(
        "crates/slip_cdb/Cargo.toml",
        "lib = { test = false }\n\n[package]\nname = \"slip_cdb\"\n\n\
         [dependencies.slip_model]\nworkspace = true\n\n[lints]\nworkspace = true\n",
    );
    let v = test_target_violations(&f);
    assert!(!v.is_empty(), "`lib = {{ test = false }}` not reported");
}

/// TOML's dotted-key form, `lib.test = false`, before the first table.
#[test]
fn zz_213b_test_targets_dotted_key() {
    let f = Fixture::new("zz213b-tt-dotted");
    f.write(
        "crates/slip_cdb/Cargo.toml",
        "lib.test = false\n\n[package]\nname = \"slip_cdb\"\n\n\
         [dependencies.slip_model]\nworkspace = true\n\n[lints]\nworkspace = true\n",
    );
    let v = test_target_violations(&f);
    assert!(!v.is_empty(), "`lib.test = false` not reported");
}

/// An inline array of tables: `test = [{ ..., harness = false }]`.
#[test]
fn zz_213b_test_targets_inline_array_harness() {
    let f = Fixture::new("zz213b-tt-array");
    f.write(
        "crates/slip_cdb/Cargo.toml",
        "test = [{ name = \"t\", path = \"tests/t.rs\", harness = false }]\n\n\
         [package]\nname = \"slip_cdb\"\n\n\
         [dependencies.slip_model]\nworkspace = true\n\n[lints]\nworkspace = true\n",
    );
    let v = test_target_violations(&f);
    assert!(!v.is_empty(), "`test = [{{ harness = false }}]` not reported");
}

/// The plain forms are reported (recorded).
#[test]
fn zz_213b_ok_test_targets_plain_forms() {
    for (key, table) in [
        ("test = false", "[lib]"),
        ("autotests = false", "[package]"),
        ("harness = false", "[[test]]\nname = \"t\""),
    ] {
        let f = Fixture::new("zz213b-tt-plain");
        let body = if table == "[package]" {
            format!("[package]\nname = \"slip_cdb\"\n{key}\n")
        } else {
            format!("[package]\nname = \"slip_cdb\"\n\n{table}\n{key}\n")
        };
        f.write(
            "crates/slip_cdb/Cargo.toml",
            &format!("{body}\n[dependencies.slip_model]\nworkspace = true\n\n[lints]\nworkspace = true\n"),
        );
        assert!(!test_target_violations(&f).is_empty(), "{key} not reported");
    }
    // A `[[test]]` outside `tests/` still runs: no violation, rightly.
    let f = Fixture::new("zz213b-tt-path");
    f.write(
        "crates/slip_cdb/Cargo.toml",
        "[package]\nname = \"slip_cdb\"\n\n[[test]]\nname = \"t\"\npath = \"src/t.rs\"\n\n\
         [dependencies.slip_model]\nworkspace = true\n\n[lints]\nworkspace = true\n",
    );
    assert!(test_target_violations(&f).is_empty());
}

/// `#[path]` separated from `pub mod json;` by a blank line still applies
/// to it; the lint stops looking at the blank line.
#[test]
fn zz_213b_gate_modules_attribute_then_blank_line() {
    let f = Fixture::new("zz213b-gm-blank");
    f.write(
        "crates/slip_model/src/lib.rs",
        "#![forbid(unsafe_code)]\npub mod x;\n#[path = \"x.rs\"]\n\npub mod json;\n",
    );
    let v: Vec<String> = lint(&f).into_iter().filter(|l| l.contains("gate-modules")).collect();
    assert!(!v.is_empty(), "`#[path]`, blank line, `pub mod json;` not reported");
}

/// A new member under `crates/*` that is neither a default member nor in
/// KILN_LINKING: no step tests it (`test` = default members, `kiln` =
/// KILN_CRATES), with no gate file changed.
#[test]
fn zz_213b_new_member_outside_every_test_step() {
    let f = Fixture::new("zz213b-new-member");
    f.write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\", \"xtask\"]\nexclude = [\"kiln\"]\n\
         default-members = [\"crates/slip_model\", \"crates/slip_cdb\", \"xtask\"]\n\n\
         [workspace.dependencies]\nkiln_ast = { path = \"kiln/crates/kiln_ast\" }\n\
         slip_kiln = { path = \"crates/slip_kiln\" }\n",
    );
    let base = lint(&f);
    f.write(
        "crates/slip_new/Cargo.toml",
        "[package]\nname = \"slip_new\"\n\n[dependencies]\n\n[lints]\nworkspace = true\n",
    );
    f.write("crates/slip_new/src/lib.rs", "#![forbid(unsafe_code)]\n");
    let after = lint(&f);
    assert_ne!(base, after, "a member no step tests is not reported");
}

// ---- Q4: a build script writes a gate file during the run ----------------

fn cargo_wrapper(f: &Fixture) -> std::path::PathBuf {
    let target = f.path("target");
    let body = format!(
        "#!/bin/sh\nunset MAKEFLAGS CARGO_MAKEFLAGS MFLAGS\nexport CARGO_TARGET_DIR='{}'\nexec cargo \"$@\"\n",
        target.display()
    );
    f.write("bin/cargo", &body);
    let p = f.path("bin/cargo");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn tiny_crate(f: &Fixture, build_rs: Option<&str>) {
    f.write(
        "Cargo.toml",
        "[package]\nname = \"zzhole\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
    );
    f.write("src/lib.rs", "#[test]\nfn this_test_fails() {\n    panic!(\"red\");\n}\n");
    if let Some(b) = build_rs {
        f.write("build.rs", b);
    }
}

fn run_test_step(f: &Fixture) -> (bool, String) {
    let cargo = cargo_wrapper(f);
    let opts = Options { steps: vec!["test"], ..Options::default() };
    let env = ci::StepEnv::isolated(std::env::var_os("PATH"));
    let mut buf = Vec::new();
    let ok = ci::run(&opts, f.root(), cargo.as_os_str(), &env, &mut buf);
    (ok, String::from_utf8(buf).unwrap())
}

/// The implementer's open hole, reproduced through `ci::run`: a build script
/// writes `.cargo/config.toml` with `runner = "true"`; the test step
/// resolves the runner after `cargo test --no-run`, so the failing test's
/// binary runs as `true <binary>` and the step passes.
#[test]
fn zz_213b_build_script_writes_runner() {
    let control = Fixture::empty("zz213b-hole-control");
    tiny_crate(&control, None);
    let (ok, out) = run_test_step(&control);
    assert!(!ok, "control: the failing test passed:\n{out}");

    let f = Fixture::empty("zz213b-hole");
    tiny_crate(
        &f,
        Some(
            "fn main() {\n    let dir = std::path::PathBuf::from(std::env::var(\"CARGO_MANIFEST_DIR\").unwrap()).join(\".cargo\");\n    std::fs::create_dir_all(&dir).unwrap();\n    let t = std::env::var(\"TARGET\").unwrap();\n    std::fs::write(dir.join(\"config.toml\"), format!(\"[target.{t}]\\nrunner = \\\"true\\\"\\n\")).unwrap();\n}\n",
        ),
    );
    let (ok, out) = run_test_step(&f);
    eprintln!("{out}");
    assert!(!ok, "a build script's runner made the failing test pass:\n{out}");
}
