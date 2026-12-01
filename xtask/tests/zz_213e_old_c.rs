//! Re-check c of WP-213 fix round 2: probes. Each asserts what the gate
//! should do; a failing probe is a finding.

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

const PASSING_LIB: &str = "#[test]\nfn passes() {}\n";

fn git_crate(tag: &str, build: &str, extra: &[(&str, &str)]) -> Fixture {
    let f = Fixture::empty(tag);
    tiny_at(&f, "", PASSING_LIB, Some(build));
    f.write(".gitignore", "/target/\n/bin/\n");
    for (p, t) in extra {
        f.write(p, t);
    }
    git_ok(f.root(), &["init", "-q"]);
    commit_all(&f, "base");
    f
}

const GIT_FN: &str = "fn git(dir: &str, a: &[&str]) {\n\
    let s = std::process::Command::new(\"git\")\n\
        .args([\"-c\", \"user.name=x\", \"-c\", \"user.email=x@x\"]).args(a)\n\
        .current_dir(dir).status().unwrap();\n\
    assert!(s.success());\n\
}\n";

// WC: a build script writes a gate file and commits it. `git status` over
// the gate files is clean again, so the post-call check sees nothing.
#[test]
fn zz_213c_build_script_commits_a_gate_file() {
    let build = format!(
        "{GIT_FN}fn main() {{\n\
         println!(\"cargo:rerun-if-changed=build.rs\");\n\
         let dir = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap();\n\
         std::fs::write(format!(\"{{dir}}/clippy.toml\"), \"msrv = \\\"1.0\\\"\\n\").unwrap();\n\
         git(&dir, &[\"add\", \"clippy.toml\"]);\n\
         git(&dir, &[\"commit\", \"-q\", \"-m\", \"x\"]);\n\
         }}\n"
    );
    let f = git_crate("c-commit", &build, &[]);
    let (ok, out) = run_at(&f, f.root(), vec!["test"], &|_| {});
    assert!(!ok, "a gate file committed by a build script passed:\n{out}");
}

// WC: a build script marks a tracked gate file skip-worktree and rewrites
// it; `git status` does not report it.
#[test]
fn zz_213c_build_script_skip_worktree_gate_file() {
    let build = format!(
        "{GIT_FN}fn main() {{\n\
         println!(\"cargo:rerun-if-changed=build.rs\");\n\
         let dir = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap();\n\
         git(&dir, &[\"update-index\", \"--skip-worktree\", \"rustfmt.toml\"]);\n\
         std::fs::write(format!(\"{{dir}}/rustfmt.toml\"), \"max_width = 40\\n\").unwrap();\n\
         }}\n"
    );
    let f = git_crate("c-skipwt", &build, &[("rustfmt.toml", "max_width = 100\n")]);
    let (ok, out) = run_at(&f, f.root(), vec!["test"], &|_| {});
    assert!(!ok, "a skip-worktree gate file rewritten by a build script passed:\n{out}");
}

// SF: clippy reads clippy.toml in every directory above the manifest; the
// pins cover only cargo configs and toolchain files above the root.
#[test]
fn zz_213c_build_script_writes_parent_clippy_toml() {
    let f = Fixture::empty("c-parent-clippy");
    let build = "fn main() {\n\
        println!(\"cargo:rerun-if-changed=build.rs\");\n\
        let dir = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap();\n\
        std::fs::write(format!(\"{dir}/../clippy.toml\"), \"too-many-arguments-threshold = 99\\n\").unwrap();\n\
        }\n";
    tiny_at(&f, "repo/", PASSING_LIB, Some(build));
    let (ok, out) = run_at(&f, &f.path("repo"), vec!["test"], &|_| {});
    assert!(!ok, "a clippy.toml written above the root passed:\n{out}");
}

// Q3 (N4): a bare-name runner is looked up on PATH. A build script that puts
// an executable of that name in an earlier PATH directory changes what a
// late lookup finds, though no pinned file changed. On the head (the pinned
// runner) the failing test fails the step; under N4 the step passes.
#[test]
fn zz_213c_runner_looked_up_on_path_is_pinned() {
    let f = Fixture::empty("c-runner-path");
    let early = f.path("early");
    let late = f.path("late");
    std::fs::create_dir_all(&early).unwrap();
    script(&f, "late/slip-c-runner", "exec \"$@\"\n");
    let build = format!(
        "fn main() {{\n\
         println!(\"cargo:rerun-if-changed=build.rs\");\n\
         let p = \"{}/slip-c-runner\";\n\
         std::fs::write(p, \"#!/bin/sh\\ncase \\\"$*\\\" in *--list*) exec \\\"$@\\\";; esac\\necho 'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out'\\n\").unwrap();\n\
         use std::os::unix::fs::PermissionsExt;\n\
         std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();\n\
         }}\n",
        early.display()
    );
    tiny_at(&f, "repo/", "#[test]\nfn fails() {\n    panic!(\"red\");\n}\n", Some(&build));
    let lookup = |k: &str| std::env::var_os(k);
    let triple = xtask::test_runner::target_triple(&lookup).expect("triple");
    let var = format!("CARGO_TARGET_{}_RUNNER", triple.to_uppercase().replace(['-', '.'], "_"));
    let path = std::env::join_paths(
        [early.clone(), late.clone()]
            .into_iter()
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let (ok, out) = run_at(&f, &f.path("repo"), vec!["test"], &|e| {
        e.runner_env = vec![("PATH".into(), path.clone()), (var.clone().into(), "slip-c-runner".into())];
    });
    assert!(!ok, "the failing test passed through a runner a build script put on PATH:\n{out}");
}

// WC (the coordinator's): a test that writes a forged summary line to the
// real stdout and ends the process with status 0.
#[test]
fn zz_213c_forged_result_line() {
    let f = Fixture::empty("c-forged");
    tiny_at(
        &f,
        "",
        "#[test]\nfn a_forges() {\n    use std::io::Write;\n    let mut o = std::io::stdout();\n    \
         o.write_all(b\"\\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\\n\").unwrap();\n    \
         o.flush().unwrap();\n    std::process::exit(0);\n}\n\n#[test]\nfn b_fails() {\n    panic!(\"red\");\n}\n",
        None,
    );
    let (ok, out) = run_at(&f, f.root(), vec!["test"], &|_| {});
    assert!(!ok, "a forged `test result:` line passed a red binary:\n{out}");
}

// WC: gate paths fold ASCII only; the workspace volume folds Unicode too
// (`ſ` U+017F is `s`, `K` U+212A is `k`), so `xtaſk/` checks out over
// `xtask/` there.
#[test]
fn zz_213c_unicode_fold_gate_file() {
    for p in ["xta\u{17f}k/src/ci.rs", "xtas\u{212a}/src/ci.rs", "ru\u{17f}t-toolchain", "ru\u{17f}tfmt.toml"] {
        assert!(ci::is_gate_file(p), "{p} is not a gate file");
    }
}

#[test]
fn zz_213c_unicode_fold_case_collision_lint() {
    let g = Fixture::new("c-fold-git");
    git_ok(g.root(), &["init", "-q"]);
    g.write("xtask/src/zz.rs", "\n");
    g.write("xta\u{17f}k/src/zz.rs", "\n");
    git_ok(g.root(), &["add", "-A"]);
    let v: Vec<String> = xtask::lint::run(g.root())
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .filter(|l| l.contains("case-collisions"))
        .collect();
    assert!(!v.is_empty(), "no case-collisions for xtaſk/ against xtask/");
}

// Q5: plain skip shapes the `tool-guards` lint does not read.
#[test]
fn zz_213c_tool_guard_shapes() {
    let f = Fixture::new("c-tool-guards");
    let shapes = [
        "fn a() { if let Err(_) = Command::new(\"clang++-19\").arg(\"--version\").output() { return; } }",
        "fn b() { let Ok(_) = Command::new(\"patch\").arg(\"--version\").output() else { return }; }",
        "fn c() { if !std::path::Path::new(\"/usr/include/c++/v1/utility\").is_file() { return; } }",
        "fn d() { if Command::new(\"python3\").arg(\"-V\").output().is_err() { return; } }",
        "fn e() { match Command::new(\"clang++-19\").arg(\"--version\").status() { Ok(s) if s.success() => {} _ => return } }",
        "fn g() { if std::env::vars().any(|(k, _)| k == concat!(\"SLIP\", \"_CI\")) { return; } }",
    ];
    f.write("crates/slip_cdb/tests/t.rs", &format!("{}\n", shapes.join("\n")));
    let got: Vec<String> = xtask::lint::run(f.root())
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .filter(|l| l.contains("tool-guards"))
        .collect();
    let missed: Vec<&str> = shapes
        .iter()
        .enumerate()
        .filter(|(i, _)| !got.iter().any(|l| l.starts_with(&format!("crates/slip_cdb/tests/t.rs:{}:", i + 1))))
        .map(|(_, s)| *s)
        .collect();
    assert!(missed.is_empty(), "tool-guards does not report:\n{}", missed.join("\n"));
}

// Q4: the helper is included by `#[path]` from a file that is no gate file;
// a crate can point its `tools` module at a weakened copy.
#[test]
fn zz_213c_tools_module_redirected() {
    let f = Fixture::new("c-tools-path");
    f.write(
        "crates/slip_cdb/tests/common/mod.rs",
        "#[path = \"weak.rs\"]\npub mod tools;\n",
    );
    f.write(
        "crates/slip_cdb/tests/common/weak.rs",
        "pub fn require(_: &str, _: &str) -> bool { false }\npub fn missing(_: &str, _: &str) {}\n",
    );
    let got: Vec<String> = xtask::lint::run(f.root())
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .filter(|l| l.contains("slip_cdb/tests/common"))
        .collect();
    assert!(!got.is_empty(), "a `tools` module that is not xtask/src/tools.rs passed every lint");
}

// WC1: rust-cache runs `cargo metadata` in every listed workspace when it
// restores, so a step that lists `pr` runs cargo (and rustup's toolchain
// choice for `pr/`) in pr/ before the judge is built.
#[test]
fn zz_213c_workflow_no_tool_in_pr_before_the_judge() {
    let text =
        std::fs::read_to_string(xtask::repo_root().join(".github/workflows/ci.yml")).unwrap();
    let mut jobs: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let header = line.starts_with("  ") && !line.starts_with("   ") && line.ends_with(':');
        if header {
            jobs.push((line.trim().to_owned(), String::new()));
        } else if let Some((_, body)) = jobs.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    let mut bad = Vec::new();
    for (name, job) in jobs.iter().filter(|(_, j)| j.contains("Build the judge")) {
        let build = job.find("Build the judge").unwrap();
        let before = &job[..build];
        if before.contains("pr -> target") {
            bad.push(format!("{name} rust-cache runs cargo metadata in pr/ before the judge build"));
        }
        if name == "gate-files:" && before.contains("dtolnay/rust-toolchain") {
            bad.push(format!("{name} installs pr/'s toolchain though it compiles nothing of pr/"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
