//! The corpus build environment through real `CMake`, GNU make and Clang.

#![cfg(target_os = "linux")]

#[path = "common/build_env.rs"]
mod build_fixture;
mod common;

use common::Fixture;
use common::slot_server::{FORMS, SlotServer};
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use xtask::corpus::build_env::{BuildEnv, Jobserver};
use xtask::corpus::find_tool;

const CHILD: &str = "XTASK_WP283_BUILD_PHASE";

fn tool(name: &str, path: &OsStr) -> PathBuf {
    find_tool(name, Some(path)).unwrap()
}

fn success(command: &mut Command) -> Output {
    let out = command.output().unwrap();
    assert!(out.status.success(), "{command:?}: {out:?}");
    out
}

fn configure(env: &BuildEnv, path: &OsStr, source: &Path, build: &Path) {
    success(
        env.command(&tool("cmake", path))
            .arg("-S")
            .arg(source)
            .arg("-B")
            .arg(build)
            .args(["-G", "Unix Makefiles", "-DCMAKE_VERBOSE_MAKEFILE=ON"])
            .arg(format!("-DCMAKE_MAKE_PROGRAM={}", tool("make", path).display()))
            .arg(format!("-DCMAKE_C_COMPILER={}", tool("clang-19", path).display()))
            .arg(format!("-DCMAKE_CXX_COMPILER={}", tool("clang++-19", path).display())),
    );
}

fn build_fixture_child(phase: &str) {
    let path = std::env::var_os("PATH").unwrap();
    let root = std::env::current_dir().unwrap();
    let tmp = root.join("scratch");
    let jobs = Jobserver::of_caller(std::env::var_os("MAKEFLAGS").as_deref()).unwrap();
    let env = BuildEnv::new(&path, &tmp, &jobs).unwrap();
    let make = tool("make", &path);
    if phase == "configure" {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/build-env");
        for project in ["proj-ok", "proj-bad"] {
            configure(&env, &path, &fixtures.join(project), &root.join(project));
        }
        return;
    }
    let build = root.join(phase);
    let mut command = env.command(&make);
    command.current_dir(&build).arg("all");
    if phase == "proj-bad" {
        let out = command.output().unwrap();
        assert_eq!(out.status.code(), Some(2), "bad project: {out:?}");
        let diagnostics = String::from_utf8_lossy(&out.stderr);
        assert!(
            diagnostics.contains("a.cpp:") && diagnostics.contains("error: expected ';'"),
            "{out:?}"
        );
        assert!(!build.join("fx").exists(), "bad project produced an executable");
        return;
    }
    success(&mut command);
    assert!(build.join("fx").is_file());
    let flags = match jobs {
        Jobserver::Fifo(path) => format!("--jobserver-auth=fifo:{}", path.display()),
        Jobserver::None => String::new(),
    };
    let makeflags = if flags.is_empty() { String::new() } else { format!(" {flags}") };
    let mut want = build_fixture::expected(&path, &tmp, Some(OsStr::new(&makeflags)));
    // GNU make 4.4.1 and /bin/sh, with CMake's three levels of make rules
    // and no terminal. VERBOSE_MAKEFILE suppresses CMake's generated -s.
    want.extend([
        ("MFLAGS".into(), flags.into()),
        ("MAKELEVEL".into(), "3".into()),
        ("PWD".into(), build.into_os_string()),
    ]);
    assert_eq!(build_fixture::recorded(&root.join(phase).join("rule-env.bin")), want);
}

#[test]
fn wp283_real_make_and_cmake_under_a_hostile_caller() {
    if let Ok(phase) = std::env::var(CHILD) {
        build_fixture_child(&phase);
        return;
    }
    let f = Fixture::empty("wp283-real-build-env");
    std::fs::create_dir(f.path("scratch")).unwrap();
    f.write("extra.mk", "all:\n\t@true\n");
    let path = std::env::var_os("PATH").unwrap();
    let hostile = build_fixture::hostile(f.root());
    let child = |phase: &str, vars: &BTreeMap<OsString, OsString>| {
        success(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "wp283_real_make_and_cmake_under_a_hostile_caller",
                    "--nocapture",
                ])
                .current_dir(f.root())
                .env_clear()
                .envs(vars)
                .env("PATH", &path)
                .env(CHILD, phase),
        )
    };
    child("configure", &hostile);
    for flags in ["n", "i", "t", "--ignore-errors", "-- CXX_FLAGS=-DINJECTED"] {
        let mut vars = hostile.clone();
        vars.insert("MAKEFLAGS".into(), flags.into());
        child("proj-bad", &vars);
    }
    // Each hostile variable is also tested alone, including GNUMAKEFLAGS=n.
    for (key, value) in &hostile {
        child("proj-bad", &BTreeMap::from([(key.clone(), value.clone())]));
    }
    child("proj-ok", &hostile);
    for form in FORMS {
        std::fs::remove_file(f.path("proj-ok/fx")).unwrap();
        let mut server = SlotServer::start(form, 1, f.root());
        let mut vars = hostile.clone();
        let flags = format!("ni{} -- CXX_FLAGS=-DINJECTED", server.makeflags());
        vars.insert("MAKEFLAGS".into(), flags.into());
        child("proj-ok", &vars);
        // make has returned the slot.
        server.wait_held(0);
    }
    // `spec/exec.md` §3: a jobserver that is announced and cannot be used
    // gives one warning, and make runs one job.
    let plain = f.path("extra.mk");
    let neither = "it is neither a fifo nor a character device";
    for (word, reason) in [
        (
            "--jobserver-auth=3,4".to_owned(),
            "the descriptor form is not supported, only `fifo:<path>`",
        ),
        (format!("--jobserver-auth=fifo:{}", plain.display()), neither),
    ] {
        std::fs::remove_file(f.path("proj-ok/fx")).unwrap();
        let vars = BTreeMap::from([("MAKEFLAGS".into(), format!(" -j4 {word}").into())]);
        let out = child("proj-ok", &vars);
        let stderr = String::from_utf8(out.stderr).unwrap();
        let said = format!("cannot use the jobserver `{word}` of MAKEFLAGS: {reason}; running");
        assert_eq!(stderr.matches("cannot use the jobserver").count(), 1, "{stderr}");
        assert!(stderr.contains(&said), "{stderr}");
    }
}

#[test]
fn wp283_clang_no_default_config_is_honoured() {
    let f = Fixture::empty("wp283-clang-default-config");
    f.write("farm/clang++.cfg", "-DFROM_CFG=1\n");
    f.write("probe.cpp", include_str!("fixtures/build-env/proj-ok/a.cpp"));
    let path = std::env::var_os("PATH").unwrap();
    let clang = f.path("farm/clang++");
    std::os::unix::fs::symlink(tool("clang++-19", &path), &clang).unwrap();
    let source = f.path("probe.cpp");
    let args = ["-no-canonical-prefixes", "-v", "-fsyntax-only"];
    let exposed = Command::new(&clang)
        .env_clear()
        .env("TMPDIR", f.root())
        .args(args)
        .arg(&source)
        .output()
        .unwrap();
    assert_eq!(exposed.status.code(), Some(1), "{exposed:?}");
    let stderr = String::from_utf8_lossy(&exposed.stderr);
    let named = format!("Configuration file: {}", f.path("farm/clang++.cfg").display());
    assert!(stderr.lines().any(|line| line == named), "{stderr}");
    assert!(stderr.contains("error: a default configuration file was read"), "{stderr}");

    let env = BuildEnv::new(&path, f.root(), &Jobserver::None).unwrap();
    let sealed = success(env.command(&clang).args(args).arg(&source));
    let stderr = String::from_utf8_lossy(&sealed.stderr);
    assert!(!stderr.lines().any(|line| line.starts_with("Configuration file: ")), "{stderr}");
}
