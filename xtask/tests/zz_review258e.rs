//! Re-check e of WP-258 fix round 4 (+ WP-281 merge): probes for "absence
//! of evidence reads as success" and "the gate re-derives the tool's
//! decision". Not for merge as is; each can become a permanent test.

#[path = "common/ci_support.rs"]
mod ci_support;
mod common;

use common::{Fixture, wp258_real_workspace, wp258_run_ref_and_gate};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

fn p_workspace(outer: &Path, files: &[(&str, &str)]) -> [PathBuf; 4] {
    let repo = outer.join("repo");
    let dirs = [repo.clone(), outer.join("target"), outer.join("cargo_home"), outer.join("home")];
    for d in &dirs[2..] {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut all: Vec<(&str, &str)> =
        vec![("Cargo.toml", "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")];
    all.extend_from_slice(files);
    wp258_real_workspace(&repo, &[("p", &all)], "");
    dirs
}

fn run(
    dirs: &[PathBuf; 4],
    scratch: &Path,
    extra: &[(&str, OsString)],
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
        extra,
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

/// d's probe again, and it must have taken the DEFERRED path (the
/// permanent test would also pass in plain mode, i.e. for the wrong reason).
#[test]
fn zz_review258e_lost_record_is_deferred_and_not_green() {
    let f = Fixture::empty("zz258e-lost");
    let outer = f.root().canonicalize().unwrap();
    let scratch = outer.join("scratch");
    let sweep = format!(
        "/// ```\n/// let _ = std::fs::remove_dir_all({:?});\n/// ```\npub fn sweep() {{}}\n",
        scratch.display().to_string()
    );
    for (tag, unit, passes) in [
        ("failing", "#[test]\nfn bad() { panic!(\"fails\") }\n", false),
        ("passing", "#[test]\nfn good() {}\n", true),
    ] {
        let dirs = p_workspace(&outer.join(tag), &[("src/lib.rs", &format!("{sweep}{unit}"))]);
        std::fs::create_dir_all(&scratch).unwrap();
        let (r, g, text) = run(&dirs, &scratch, &[]);
        let out = String::from_utf8_lossy(&g.stdout);
        eprintln!("{tag}:\n{text}");
        assert_eq!(r.status.success(), passes, "{tag}\n{text}");
        assert_eq!(g.status.success(), passes, "{tag}\n{text}");
        assert!(out.contains("test: accounted 1/1 (run 1, not in gate 0)"), "{tag}: not deferred\n{text}");
        assert!(!out.contains("running through cargo"), "{tag}\n{text}");
    }
}

/// A build script that re-runs in B (`rerun-if-env-changed` on the plan
/// variable) and removes the session directory before any wrapper
/// connects: every wrapper exits 2, `R = ∅`, the attempt is void and the
/// plain run's status is the verdict, failing and passing.
#[test]
fn zz_review258e_build_script_removes_the_socket_in_b() {
    let f = Fixture::empty("zz258e-bs");
    let outer = f.root().canonicalize().unwrap();
    let scratch = outer.join("scratch");
    let build = "fn main() {\n    println!(\"cargo:rerun-if-env-changed=SLIP_CI_TEST_PLAN\");\n    \
                 if let Some(v) = std::env::var_os(\"SLIP_CI_TEST_PLAN\") {\n        \
                 let v = v.into_string().unwrap();\n        let (sock, _) = v.rsplit_once(':').unwrap();\n        \
                 let dir = std::path::Path::new(sock).parent().unwrap();\n        \
                 std::fs::remove_dir_all(dir).unwrap();\n        \
                 std::fs::write(std::path::Path::new(&std::env::var(\"OUT_DIR\").unwrap()).join(\"rm\"), sock).unwrap();\n    }\n}\n";
    for (tag, unit, passes) in [
        ("failing", "#[test]\nfn bad() { panic!(\"fails\") }\n", false),
        ("passing", "#[test]\nfn good() {}\n", true),
    ] {
        let dirs = p_workspace(
            &outer.join(tag),
            &[("build.rs", build), ("src/lib.rs", unit), ("tests/it.rs", "#[test]\nfn it() {}\n")],
        );
        std::fs::create_dir_all(&scratch).unwrap();
        let (r, g, text) = run(&dirs, &scratch, &[]);
        eprintln!("{tag}:\n{text}");
        assert_eq!(r.status.success(), passes, "{tag}\n{text}");
        assert_eq!(g.status.success(), passes, "{tag}: gate differs from cargo\n{text}");
    }
}

/// Every record replays green but B failed (a failing doc test): the gate
/// says FAILED, deferred.
#[test]
fn zz_review258e_records_pass_but_b_failed() {
    let f = Fixture::empty("zz258e-bf");
    let outer = f.root().canonicalize().unwrap();
    let scratch = outer.join("scratch");
    let lib = "/// ```\n/// assert_eq!(1, 2);\n/// ```\npub fn d() {}\n#[test]\nfn good() {}\n";
    let dirs = p_workspace(&outer, &[("src/lib.rs", lib), ("tests/it.rs", "#[test]\nfn it() {}\n")]);
    std::fs::create_dir_all(&scratch).unwrap();
    let (r, g, text) = run(&dirs, &scratch, &[]);
    let out = String::from_utf8_lossy(&g.stdout);
    eprintln!("{text}");
    assert_eq!(r.status.code(), Some(101), "{text}");
    assert_eq!(g.status.code(), Some(1), "{text}");
    assert!(out.contains("test: accounted 2/2 (run 2, not in gate 0)"), "not deferred\n{text}");
}

/// A build script that forges a request for a member of `E` with the
/// session's token (it sees `SLIP_CI_TEST_PLAN`), naming `/bin/true` as
/// the runner. Cargo's own request is then a duplicate: FAILED, never ok.
#[test]
fn zz_review258e_forged_record_from_build_script_is_not_green() {
    let f = Fixture::empty("zz258e-fg");
    let outer = f.root().canonicalize().unwrap();
    let scratch = outer.join("scratch");
    // The forged request goes through the real wrapper: `xtask ci-run-test
    // /bin/true <every deps/p-* file>`; exactly one of them is a member.
    let xtask = env!("CARGO_BIN_EXE_xtask");
    let build = format!(
        "fn main() {{\n    println!(\"cargo:rerun-if-env-changed=SLIP_CI_TEST_PLAN\");\n    \
         if std::env::var_os(\"SLIP_CI_TEST_PLAN\").is_none() {{ return; }}\n    \
         let out = std::path::PathBuf::from(std::env::var(\"OUT_DIR\").unwrap());\n    \
         let deps = out.ancestors().nth(3).unwrap().join(\"deps\");\n    \
         for e in std::fs::read_dir(&deps).unwrap() {{\n        let p = e.unwrap().path();\n        \
         let n = p.file_name().unwrap().to_string_lossy().into_owned();\n        \
         if n.starts_with(\"p-\") && !n.contains('.') {{\n            \
         let s = std::process::Command::new({xtask:?}).args([\"ci-run-test\", \"/bin/true\"]).arg(&p).status().unwrap();\n            \
         std::fs::write(out.join(format!(\"forged-{{n}}\")), format!(\"{{s:?}}\")).unwrap();\n        }}\n    }}\n}}\n"
    );
    for (tag, unit, passes) in [
        ("failing", "#[test]\nfn bad() { panic!(\"fails\") }\n", false),
        ("passing", "#[test]\nfn good() {}\n", true),
    ] {
        let dirs = p_workspace(&outer.join(tag), &[("build.rs", &build), ("src/lib.rs", unit)]);
        std::fs::create_dir_all(&scratch).unwrap();
        let (r, g, text) = run(&dirs, &scratch, &[]);
        eprintln!("{tag}:\n{text}");
        assert_eq!(r.status.success(), passes, "{tag}\n{text}");
        if !passes {
            assert!(!g.status.success(), "{tag}: green where cargo failed\n{text}");
        }
    }
}

/// check-accounting.py with the workflow's N at 10 or more (the partition
/// is tested up to 12): a complete, passing set must pass. It fails today
/// because the `k` values are sorted as strings ([1, 10, 2, ...]).
#[test]
fn zz_review258e_accounting_check_passes_ten_slices() {
    let f = Fixture::empty("zz258e-acc10");
    let dir = f.root().join("records");
    let n = 10;
    let items: Vec<String> = (0..n).map(|i| format!("\"p::test::t{i:02}\"")).collect();
    for k in 1..=n {
        let sub = dir.join(format!("gate-kiln-{k}/accounting"));
        std::fs::create_dir_all(&sub).unwrap();
        let once = if k == 1 { "\"clippy\"" } else { "" };
        let json = format!(
            "{{\"schema\": 1, \"step\": \"kiln\", \"shard\": {{\"k\": {k}, \"n\": {n}}}, \
             \"mode\": \"deferred\", \"b_ok\": true, \"ok\": true, \"items\": [{}], \
             \"ran\": [{{\"item\": {}, \"ok\": true}}], \"not_in_gate\": [], \"once\": [{once}]}}\n",
            items.join(", "),
            items[k - 1]
        );
        std::fs::write(sub.join(format!("kiln.{k}-of-{n}.json")), json).unwrap();
    }
    let script = xtask::repo_root().join(".github/scripts/check-accounting.py");
    let out = std::process::Command::new("python3")
        .arg("-I")
        .arg(script)
        .args(["--step", "kiln"])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
