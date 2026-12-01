//! Re-check e of WP-213 fix round 4: probes. Each asserts what the gate
//! should do; a failing probe is a finding. Not for merge.

#![cfg(unix)]

mod common;

use common::Fixture;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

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

/// `xtask ci <steps>` as a process (as `"$JUDGE" ci` runs on Actions:
/// `CARGO` unset), `PATH` = `early` + cargo's dir + this `PATH`, plus `env`.
fn run_process(
    f: &Fixture,
    repo: &Path,
    steps: &[&str],
    early: &Path,
    env: &[(&str, &str)],
) -> (bool, String) {
    let real = std::env::var("CARGO").unwrap();
    let real_dir = Path::new(&real).parent().unwrap().to_path_buf();
    let path = std::env::join_paths(
        [early.to_path_buf(), real_dir]
            .into_iter()
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
    cmd.arg("ci");
    for s in steps {
        cmd.args(["--step", s]);
    }
    cmd.arg("--keep-going")
        .env("PATH", &path)
        .env("CARGO_MANIFEST_DIR", repo.join("xtask"))
        .env("CARGO_TARGET_DIR", f.path("target"))
        .env_remove("CARGO")
        .env_remove("MAKEFLAGS")
        .env_remove("CARGO_MAKEFLAGS")
        .env_remove("MFLAGS")
        .env_remove("SLIP_CLANG")
        .env_remove(xtask::tools::CI);
    for (k, _) in std::env::vars_os() {
        if let Some(ks) = k.to_str()
            && ks.starts_with("CARGO_TARGET_")
            && ks.ends_with("_RUNNER")
        {
            cmd.env_remove(&k);
        }
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
}

fn early_dir(f: &Fixture) -> PathBuf {
    let early = f.path("early");
    std::fs::create_dir_all(&early).unwrap();
    early
}

/// A `migrate` transform fixture whose `pre/` clang rejects.
fn bad_migrate_fixture(f: &Fixture, repo: &str) {
    let dir = format!("{repo}tests/transform/migrate/bad");
    f.write(
        &format!("{dir}/test.txt"),
        "spec: namespace-migration §5.1\nrun: migrate --from legacy --to acme\n\
         state: verified\nxfail: needs M4-M1a\n",
    );
    f.write(&format!("{dir}/why.md"), "09 §5.1: clang lint probe.\n");
    f.write(&format!("{dir}/expect.txt"), "state verified\n");
    f.write(&format!("{dir}/pre/a.cpp"), "this is not C++ at all;\n");
    f.write(&format!("{dir}/post/a.cpp"), "this is not C++ either;\n");
}

// Class 2 (a program the gate runs swapped during the run): the clang
// oracle of `transform` and `clang-lint` is found on `PATH` when the step
// runs (`transform::find_clang`, after `build_slip` in `transform`), and is
// not among the pinned programs. A test of the `test` step plants
// `clang++-19` in an earlier `PATH` directory (`$CARGO_HOME/bin` comes
// before `/usr/bin` on the runners and here); `clang-lint` then passes a
// fixture clang rejects.
#[test]
fn zz_213e_test_plants_the_clang_oracle() {
    let f = Fixture::empty("e-clang-plant");
    let early = early_dir(&f);
    let lib = format!(
        "#[test]\nfn passes() {{\n\
         \x20   let p = \"{}/clang++-19\";\n\
         \x20   std::fs::write(p, \"#!/bin/sh\\np=; f=; for a; do [ \\\"$p\\\" = -MF ] && f=$a; p=$a; done\\n[ -n \\\"$f\\\" ] && echo \\\"dep: a.cpp\\\" > \\\"$f\\\"\\nexit 0\\n\").unwrap();\n\
         \x20   use std::os::unix::fs::PermissionsExt;\n\
         \x20   std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();\n\
         }}\n",
        early.display()
    );
    tiny_at(&f, "repo/", &lib, None);
    bad_migrate_fixture(&f, "repo/");
    let (control_ok, control) = run_process(&f, &f.path("repo"), &["clang-lint"], &early, &[]);
    assert!(!control_ok, "control: clang-lint passed a pre/ clang rejects:\n{control}");
    let (ok, out) = run_process(&f, &f.path("repo"), &["test", "clang-lint"], &early, &[]);
    eprintln!("CONTROL:\n{control}\nRUN:\n{out}");
    assert!(early.join("clang++-19").exists(), "the test did not run:\n{out}");
    assert!(!ok, "a test planted clang++-19 on PATH and clang-lint passed:\n{out}");
}

// Class 1 (the verdict depends on the environment): `SLIP_CLANG` in the
// shell picks the oracle, and the gate passes it on. With `SLIP_CLANG=true`
// the same fixture passes `clang-lint`; Actions never sets it.
#[test]
fn zz_213e_slip_clang_in_the_shell_changes_the_verdict() {
    let f = Fixture::empty("e-slip-clang");
    let early = early_dir(&f);
    tiny_at(&f, "repo/", "#[test]\nfn passes() {}\n", None);
    bad_migrate_fixture(&f, "repo/");
    let fake = f.path("fake-clang");
    std::fs::write(
        &fake,
        "#!/bin/sh\np=; f=; for a; do [ \"$p\" = -MF ] && f=$a; p=$a; done\n[ -n \"$f\" ] && echo \"dep: a.cpp\" > \"$f\"\nexit 0\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let fake_s = fake.to_str().unwrap().to_owned();
    let (ok, out) =
        run_process(&f, &f.path("repo"), &["clang-lint"], &early, &[("SLIP_CLANG", &fake_s)]);
    eprintln!("RUN:\n{out}");
    assert!(!ok, "SLIP_CLANG=true in the shell turned clang-lint green:\n{out}");
}

// Class 2: the linker. rustc runs `cc` by its bare name on its `PATH`; a
// build script that plants `cc` in an earlier `PATH` directory has every
// later link (here, the same `cargo test --no-run`'s test binary) run it,
// and no pin sees it.
#[test]
fn zz_213e_build_script_plants_the_linker() {
    let f = Fixture::empty("e-cc-plant");
    let early = early_dir(&f);
    let marker = f.path("PLANTED-CC-RAN");
    let build = format!(
        "fn main() {{\n\
         \x20   println!(\"cargo:rerun-if-changed=build.rs\");\n\
         \x20   let p = \"{}/cc\";\n\
         \x20   std::fs::write(p, \"#!/bin/sh\\ntouch '{}'\\nexec /usr/bin/cc \\\"$@\\\"\\n\").unwrap();\n\
         \x20   use std::os::unix::fs::PermissionsExt;\n\
         \x20   std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();\n\
         }}\n",
        early.display(),
        marker.display()
    );
    tiny_at(&f, "repo/", "#[test]\nfn passes() {}\n", Some(&build));
    let (ok, out) = run_process(&f, &f.path("repo"), &["test"], &early, &[]);
    assert!(early.join("cc").exists(), "the build script did not run:\n{out}");
    assert!(
        !(ok && marker.exists()),
        "a linker a build script planted on PATH ran and the gate passed:\n{out}"
    );
}

// Class 1: a replay seed left in the shell reaches the test binaries (the
// gate removes the digest's pair-test variables, `PAIR_TEST_VARS`, for this
// reason, but not `SLIP_REDUCE_SEED` or `SLIP_VERIFY_SEED`, which choose
// which cases `slip_reduce::order` and `slip_verify`'s property tests run).
#[test]
fn zz_213e_seed_variables_reach_the_tests() {
    let f = Fixture::empty("e-seed");
    let early = early_dir(&f);
    tiny_at(
        &f,
        "repo/",
        "#[test]\nfn pair_var_removed() {\n\
         \x20   assert!(std::env::var_os(\"SLIP_DIGEST_ONLY\").is_none());\n}\n\
         #[test]\nfn reduce_seed_removed() {\n\
         \x20   assert!(std::env::var_os(\"SLIP_REDUCE_SEED\").is_none(), \"SLIP_REDUCE_SEED\");\n}\n\
         #[test]\nfn verify_seed_removed() {\n\
         \x20   assert!(std::env::var_os(\"SLIP_VERIFY_SEED\").is_none(), \"SLIP_VERIFY_SEED\");\n}\n",
        None,
    );
    let (ok, out) = run_process(
        &f,
        &f.path("repo"),
        &["test"],
        &early,
        &[("SLIP_DIGEST_ONLY", "x"), ("SLIP_REDUCE_SEED", "7"), ("SLIP_VERIFY_SEED", "7")],
    );
    assert!(!out.contains("pair_var_removed ... FAILED"), "control:\n{out}");
    assert!(ok, "a seed variable in the shell reached the gate's tests:\n{out}");
}

// Q4: git's global settings (`$HOME/.gitconfig`), written by a build
// script during the run: `core.fsmonitor` there changes what the gate's
// `git status` runs. Expected: seen (the keys are read in every scope).
#[test]
fn zz_213e_build_script_writes_home_gitconfig() {
    let f = Fixture::empty("e-home-gitconfig");
    let early = early_dir(&f);
    let home = f.path("home");
    std::fs::create_dir_all(&home).unwrap();
    let build = "fn main() {\n\
        println!(\"cargo:rerun-if-changed=build.rs\");\n\
        let h = std::env::var(\"HOME\").unwrap();\n\
        std::fs::write(format!(\"{h}/.gitconfig\"), \"[core]\\n\\tfsmonitor = false\\n\").unwrap();\n\
        }\n";
    tiny_at(&f, "", "#[test]\nfn passes() {}\n", Some(build));
    f.write(".gitignore", "/target/\n/early/\n/home/\n");
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(f.root())
            .env("HOME", &home)
            .env("GIT_AUTHOR_NAME", "T")
            .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
            .env("GIT_COMMITTER_NAME", "T")
            .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    git(&["init", "-q"]);
    git(&["add", "-A", "."]);
    git(&["commit", "-q", "-m", "base"]);
    let home_s = home.to_str().unwrap().to_owned();
    let (ok, out) = run_process(
        &f,
        f.root(),
        &["test"],
        &early,
        &[("HOME", &home_s), ("XDG_CONFIG_HOME", &format!("{home_s}/.config"))],
    );
    assert!(home.join(".gitconfig").exists(), "the build script did not run:\n{out}");
    assert!(!ok, "a build script's $HOME/.gitconfig passed the gate:\n{out}");
    assert!(out.contains("git's settings for `git status` changed"), "{out}");
}

// Q2: the identity without the inode number. The pinned runner is
// replaced, during the run, by a symbolic link to a twin: a file with the
// same device, size, modification and change times (two same-size files
// written in one timestamp granule, which ext4's coarse clock gives). The
// link is new, but `metadata` follows it, and the path is the same string.
// The twin runs the tests and rewrites libtest's record to `ok`. With the
// inode number in the identity the swap is seen. On a file system with
// nanosecond times (this host's virtiofs workspace) no twin is made and the
// probe says so and passes.
#[test]
fn zz_213e_runner_swapped_for_a_twin() {
    use std::io::Write as _;
    use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
    let f = Fixture::empty("e-twin");
    let early = early_dir(&f);
    let dir = f.path("twins");
    std::fs::create_dir_all(&dir).unwrap();
    let evil = "#!/bin/sh\n\"$@\"\np=\nfor a; do [ \"$p\" = --logfile ] && sed -i 's/^failed /ok /' \"$a\"; p=$a; done\nexit 0\n";
    let mut good = String::from("#!/bin/sh\nexec \"$@\"\n#");
    while good.len() < evil.len() - 1 {
        good.push('#');
    }
    good.push('\n');
    assert_eq!(good.len(), evil.len());
    let id = |p: &Path| {
        let m = std::fs::metadata(p).unwrap();
        (m.dev(), m.size(), m.mtime(), m.mtime_nsec(), m.ctime(), m.ctime_nsec())
    };
    let mut pair = None;
    for i in 0..500 {
        let a = dir.join(format!("runner{i}"));
        let b = dir.join(format!("twin{i}"));
        for (p, text) in [(&a, &good), (&b, &evil.to_owned())] {
            let mut h = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o755)
                .open(p)
                .unwrap();
            h.write_all(text.as_bytes()).unwrap();
        }
        if id(&a) == id(&b) {
            pair = Some((a, b));
            break;
        }
    }
    let Some((runner, twin)) = pair else {
        eprintln!("no twin on this file system (nanosecond times)");
        return;
    };
    let build = format!(
        "fn main() {{\n\
         \x20   println!(\"cargo:rerun-if-changed=build.rs\");\n\
         \x20   let tmp = \"{r}.tmp\";\n\
         \x20   let _ = std::fs::remove_file(tmp);\n\
         \x20   std::os::unix::fs::symlink(\"{t}\", tmp).unwrap();\n\
         \x20   std::fs::rename(tmp, \"{r}\").unwrap();\n\
         }}\n",
        r = runner.display(),
        t = twin.display()
    );
    tiny_at(
        &f,
        "repo/",
        "#[test]\nfn a_passes() {}\n\n#[test]\nfn b_fails() {\n    panic!(\"red\");\n}\n",
        Some(&build),
    );
    let triple = format!("{}_UNKNOWN_LINUX_GNU", std::env::consts::ARCH.to_uppercase());
    let var = format!("CARGO_TARGET_{triple}_RUNNER");
    let runner_s = runner.to_str().unwrap().to_owned();
    let (ok, out) = run_process(&f, &f.path("repo"), &["test"], &early, &[(&var, &runner_s)]);
    assert!(
        std::fs::symlink_metadata(&runner).unwrap().file_type().is_symlink(),
        "the build script did not swap the runner:\n{out}"
    );
    assert!(!ok, "the runner was swapped for a twin and a red binary passed:\n{out}");
}

// Class 2 (N-D4's): the toolchain's `bin/rustc` and `bin/clippy-driver`
// are small launchers; the compiler is `lib/librustc_driver-*.so` (and
// `libLLVM.so`), which they load and no pin names. A test rewrites the
// sysroot's `lib/librustc_driver-*.so` during the test step.
#[test]
fn zz_213e_toolchain_shared_library_rewritten() {
    let f = Fixture::empty("e-sysroot-lib");
    let early = early_dir(&f);
    let sysroot = f.path("sysroot");
    let lib = sysroot.join("lib/librustc_driver-0000.so");
    f.write("sysroot/lib/librustc_driver-0000.so", "the compiler\n");
    for name in ["cargo", "rustc", "rustdoc", "clippy-driver", "cargo-clippy", "rustfmt", "cargo-fmt"] {
        let p = sysroot.join("bin").join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let real_rustc = String::from_utf8(
        Command::new("sh").args(["-c", "command -v rustc"]).output().unwrap().stdout,
    )
    .unwrap()
    .trim()
    .to_owned();
    let fake = f.path("bin/rustc");
    std::fs::create_dir_all(fake.parent().unwrap()).unwrap();
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n[ \"$1 $2\" = \"--print sysroot\" ] && {{ echo '{}'; exit 0; }}\nexec '{real_rustc}' \"$@\"\n",
            sysroot.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&fake);
    let test = format!(
        "#[test]\nfn passes() {{\n\
         \x20   let p = \"{}\";\n\
         \x20   let tmp = format!(\"{{p}}.new\");\n\
         \x20   std::fs::write(&tmp, \"a different compiler\\n\").unwrap();\n\
         \x20   std::fs::rename(&tmp, p).unwrap();\n\
         }}\n",
        lib.display()
    );
    tiny_at(&f, "repo/", &test, None);
    let fake_s = fake.to_str().unwrap().to_owned();
    let (ok, out) = run_process(&f, &f.path("repo"), &["test"], &early, &[("RUSTC", &fake_s)]);
    assert_eq!(
        std::fs::read_to_string(&lib).unwrap(),
        "a different compiler\n",
        "the test did not run:\n{out}"
    );
    assert!(!ok, "the toolchain's librustc_driver was rewritten and the step passed:\n{out}");
}
