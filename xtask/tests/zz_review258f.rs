//! Re-check f of WP-258 fix round 5: probes (not for landing as is).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/ci_support.rs"]
mod ci_support;
mod common;

use common::{Fixture, wp258_real_workspace, wp258_run_ref_and_gate};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use xtask::ci;

fn p_workspace(outer: &Path, files: &[(&str, &str)], config: &str) -> [PathBuf; 4] {
    let repo = outer.join("repo");
    let dirs = [repo.clone(), outer.join("target"), outer.join("cargo_home"), outer.join("home")];
    for d in &dirs[2..] {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut all: Vec<(&str, &str)> =
        vec![("Cargo.toml", "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")];
    all.extend_from_slice(files);
    wp258_real_workspace(&repo, &[("p", &all)], config);
    dirs
}

fn ref_and_gate(
    dirs: &[PathBuf; 4],
    scratch: &Path,
    extra_env: &[(&str, OsString)],
) -> (std::process::Output, std::process::Output, String) {
    let [repo, target, cargo_home, home] = dirs;
    let (r, g) = wp258_run_ref_and_gate(
        repo,
        cargo_home,
        home,
        target,
        scratch,
        Path::new(env!("CARGO_BIN_EXE_xtask")),
        "test",
        &[],
        extra_env,
        None,
    );
    let text = format!(
        "--- gate stdout ---\n{}\n--- gate stderr ---\n{}\n--- reference stderr ---\n{}",
        String::from_utf8_lossy(&g.stdout),
        String::from_utf8_lossy(&g.stderr),
        String::from_utf8_lossy(&r.stderr)
    );
    (r, g, text)
}

/// Real-cargo shape of "no wrapper reaches the gate" (item 7 / N1): a
/// build script that re-runs in B emits `cargo:rustc-env=SLIP_CI_TEST_PLAN=
/// <value>`; cargo passes build-script `rustc-env` to the processes it runs
/// for `cargo test`, the runner included. Three values:
/// - an unreachable name: every wrapper exits 2, `R = ∅`, void, plain run,
///   cargo's verdict, the N1 note;
/// - the live gate's name with a wrong token: a violation, FAILED both ways;
/// - an impostor gate (a detached child of the build script listening on
///   its own abstract name and answering `P` to everything): every wrapper
///   exits 0 without the gate holding a record, `R = ∅`, void, plain run,
///   cargo's verdict (a failing test must fail).
#[test]
fn zz_review258f_rustc_env_plan_from_build_script() {
    let f = Fixture::empty("zz258f-rustc-env");
    let outer = f.root().canonicalize().unwrap();
    let scratch = outer.join("scratch");
    for kind in ["unreachable", "wrong-token", "impostor"] {
        let build = format!(
            r#"use std::io::{{Read, Write}};
fn main() {{
    println!("cargo:rerun-if-env-changed=SLIP_CI_TEST_PLAN");
    if std::env::var_os("ZZ_IMPOSTOR").is_some() {{
        use std::os::linux::net::SocketAddrExt;
        let a = std::os::unix::net::SocketAddr::from_abstract_name(b"slip-ci-s-zzimpostor258f").unwrap();
        let l = std::os::unix::net::UnixListener::bind_addr(&a).unwrap();
        l.set_nonblocking(true).unwrap();
        let t = std::time::Instant::now();
        while t.elapsed() < std::time::Duration::from_secs(90) {{
            match l.accept() {{
                Ok((mut s, _)) => {{
                    s.set_nonblocking(false).unwrap();
                    let mut b = Vec::new();
                    let _ = s.read_to_end(&mut b);
                    let _ = s.write_all(b"P");
                }}
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(5)),
            }}
        }}
        return;
    }}
    let Some(v) = std::env::var_os("SLIP_CI_TEST_PLAN") else {{ return }};
    let v = v.into_string().unwrap();
    let (name, _) = v.rsplit_once(':').unwrap();
    let kind = "{kind}";
    let value = match kind {{
        "unreachable" => "slip-ci-s-unreachable:0123".to_owned(),
        "wrong-token" => format!("{{name}}:ffffffffffffffffffffffffffffffff"),
        _ => {{
            std::process::Command::new(std::env::current_exe().unwrap())
                .env("ZZ_IMPOSTOR", "1")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(300));
            "slip-ci-s-zzimpostor258f:0123".to_owned()
        }}
    }};
    println!("cargo:rustc-env=SLIP_CI_TEST_PLAN={{value}}");
}}
"#
        );
        for (tag, unit, passes) in [
            ("failing", "#[test]\nfn bad() { panic!(\"fails\") }\n", false),
            ("passing", "#[test]\nfn good() {}\n", true),
        ] {
            let files = [
                ("build.rs", build.as_str()),
                ("src/lib.rs", unit),
                ("tests/it.rs", "#[test]\nfn it() {}\n"),
            ];
            let dirs = p_workspace(&outer.join(kind).join(tag), &files, "");
            std::fs::create_dir_all(&scratch).unwrap();
            let (r, g, text) = ref_and_gate(&dirs, &scratch, &[]);
            let out = String::from_utf8_lossy(&g.stdout);
            let what = format!("{kind} {tag}\n{text}");
            assert_eq!(r.status.success(), passes, "{what}");
            eprintln!("==== {kind} {tag}: gate {:?}\n{out}", g.status.code());
            match kind {
                "wrong-token" => {
                    assert_eq!(g.status.code(), Some(1), "{what}");
                    assert!(out.contains("error: test accounting: a request with a wrong token"), "{what}");
                }
                _ => {
                    assert_eq!(g.status.success(), passes, "gate differs from cargo: {what}");
                    let void = format!(
                        "test: note: running through cargo, serially (no record of 2 of 2 test binaries{})",
                        ci::NO_RECORD_CAUSES
                    );
                    assert!(out.contains(&void), "{what}");
                }
            }
        }
    }
}

/// Two gates at once on one host (two `xtask ci --step test` on two
/// workspaces, started together): both defer, neither sees the other's
/// wrappers, each verdict is its own cargo's.
#[test]
fn zz_review258f_two_concurrent_gates() {
    let f = Fixture::empty("zz258f-two");
    let outer = f.root().canonicalize().unwrap();
    let handles: Vec<_> = [("a", true), ("b", false)]
        .into_iter()
        .map(|(tag, passes)| {
            let outer = outer.join(tag);
            std::thread::spawn(move || {
                let unit = if passes {
                    "#[test]\nfn good() { std::thread::sleep(std::time::Duration::from_millis(500)); }\n"
                } else {
                    "#[test]\nfn bad() { std::thread::sleep(std::time::Duration::from_millis(500)); panic!(\"x\") }\n"
                };
                let dirs = p_workspace(&outer, &[("src/lib.rs", unit), ("tests/it.rs", "#[test]\nfn it() {}\n")], "");
                let scratch = outer.join("scratch");
                std::fs::create_dir_all(&scratch).unwrap();
                let (r, g, text) = ref_and_gate(&dirs, &scratch, &[]);
                let out = String::from_utf8_lossy(&g.stdout).into_owned();
                assert_eq!(r.status.success(), passes, "{tag}\n{text}");
                assert_eq!(g.status.success(), passes, "{tag}\n{text}");
                assert!(out.contains("test: accounted 2/2 (run 2, not in gate 0)"), "{tag}\n{text}");
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
}

/// Q2: the adversarial composition. A build script that re-runs in B holds
/// the real plan (its environment); it (1) starts an impostor gate on its
/// own abstract name that answers `P` to everything, (2) forges, with the
/// real token, one record per test binary of its package naming
/// `/bin/true` as runner, and (3) emits `cargo:rustc-env` pointing its
/// package's wrappers at the impostor. Cargo's own requests then never
/// reach the real gate (no duplicate), `R = E` holds with forged records,
/// and the failing test is replayed as `/bin/true`. Does the gate say ok
/// while `cargo test` fails?
#[test]
fn zz_review258f_impostor_plus_forge() {
    let f = Fixture::empty("zz258f-impostor-forge");
    let outer = f.root().canonicalize().unwrap();
    let scratch = outer.join("scratch");
    let xtask = env!("CARGO_BIN_EXE_xtask");
    let build = format!(
        r#"use std::io::{{Read, Write}};
fn main() {{
    println!("cargo:rerun-if-env-changed=SLIP_CI_TEST_PLAN");
    if std::env::var_os("ZZ_IMPOSTOR").is_some() {{
        use std::os::linux::net::SocketAddrExt;
        let a = std::os::unix::net::SocketAddr::from_abstract_name(b"slip-ci-s-zzimpostorforge").unwrap();
        let l = std::os::unix::net::UnixListener::bind_addr(&a).unwrap();
        l.set_nonblocking(true).unwrap();
        let t = std::time::Instant::now();
        while t.elapsed() < std::time::Duration::from_secs(90) {{
            match l.accept() {{
                Ok((mut s, _)) => {{
                    s.set_nonblocking(false).unwrap();
                    let mut b = Vec::new();
                    let _ = s.read_to_end(&mut b);
                    let _ = s.write_all(b"P");
                }}
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(5)),
            }}
        }}
        return;
    }}
    if std::env::var_os("SLIP_CI_TEST_PLAN").is_none() {{ return; }}
    std::process::Command::new(std::env::current_exe().unwrap())
        .env("ZZ_IMPOSTOR", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let deps = out.ancestors().nth(3).unwrap().join("deps");
    for e in std::fs::read_dir(&deps).unwrap() {{
        let p = e.unwrap().path();
        let n = p.file_name().unwrap().to_string_lossy().into_owned();
        if (n.starts_with("p-") || n.starts_with("it-")) && !n.contains('.') {{
            let s = std::process::Command::new({xtask:?}).args(["ci-run-test", "/bin/true"]).arg(&p).status().unwrap();
            std::fs::write(out.join(format!("forged-{{n}}")), format!("{{s:?}}")).unwrap();
        }}
    }}
    std::thread::sleep(std::time::Duration::from_millis(300));
    println!("cargo:rustc-env=SLIP_CI_TEST_PLAN=slip-ci-s-zzimpostorforge:0123");
}}
"#
    );
    let files = [
        ("build.rs", build.as_str()),
        ("src/lib.rs", "#[test]\nfn bad() { panic!(\"fails\") }\n"),
        ("tests/it.rs", "#[test]\nfn it() {}\n"),
    ];
    let dirs = p_workspace(&outer.join("w"), &files, "");
    std::fs::create_dir_all(&scratch).unwrap();
    let (r, g, text) = ref_and_gate(&dirs, &scratch, &[]);
    eprintln!("==== impostor+forge: reference {:?}, gate {:?}\n{text}", r.status.code(), g.status.code());
    assert!(!r.status.success(), "{text}");
    assert!(!g.status.success(), "GREEN while cargo test fails\n{text}");
}
