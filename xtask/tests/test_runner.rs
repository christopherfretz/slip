//! Unit and integration tests for `xtask::test_runner` (`docs/wp/WP-206.md`).

#![cfg(unix)]

mod common;

use common::Fixture;
use slip_exec::jobserver::{self, Kind, Pool};
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::OpenOptions;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use xtask::test_runner::{
    self, BinaryResult, BinarySpec, ConcurrencyLimit, FailureReason, PackageMeta, RunOptions,
    RunSummary, SkippedTarget, TargetKey, TargetMeta, WorkspaceMeta,
};

fn script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    let full = format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}");
    let path = f.path(rel);
    common::write_executable(&path, full).unwrap();
    path
}

fn spec_for(name: &str, exe: PathBuf) -> BinarySpec {
    BinarySpec {
        name: name.to_owned(),
        timing_key: format!("pkg::test::{name}"),
        display_path: format!("tests/{name}.rs ({})", exe.display()),
        target_key: Some(TargetKey {
            package_id: "path+file:///pkg#0.0.0".to_owned(),
            name: name.to_owned(),
            kind: vec!["test".to_owned()],
            src_path: PathBuf::from(format!("/pkg/tests/{name}.rs")),
        }),
        executable: exe,
        args: Vec::new(),
        cwd: None,
        env: Vec::new(),
        expected_tests: None,
    }
}

fn mkfifo(f: &Fixture, name: &str, n: usize) -> (PathBuf, std::fs::File) {
    let fifo = f.path(name);
    let st = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(st.success());
    let mut hold = OpenOptions::new().read(true).write(true).open(&fifo).unwrap();
    if n > 0 {
        hold.write_all(&vec![b'+'; n]).unwrap();
    }
    assert_eq!(jobserver::status(&fifo).unwrap(), n);
    (fifo, hold)
}

fn assert_fifo_tokens_returned(pool: &Pool, fifo: &Path, expected: usize) {
    // The helper can still be in a read for a request already served by the
    // implicit token. Hold the implicit slot and ask for a real FIFO byte.
    // Delivery of that byte confirms the helper has cleared its read.
    let implicit = pool.try_acquire().expect("the scheduler returned the implicit token");
    assert_eq!(implicit.kind(), Kind::Implicit);
    let (tx, rx) = std::sync::mpsc::channel();
    let request = pool.request(move |token| {
        let _ = tx.send(token);
    });
    let pooled =
        rx.recv_timeout(Duration::from_mins(1)).expect("the scheduler returned a FIFO byte");
    assert_eq!(pooled.kind(), Kind::Pool(b'+'));
    drop(request);
    drop(pooled);
    drop(implicit);
    assert_eq!(jobserver::status(fifo).unwrap(), expected, "all jobserver tokens must be returned");
}

fn fixture_workspace_meta() -> (WorkspaceMeta, String) {
    let kiln_id = "path+file:///workspace/slip/crates/slip_kiln#0.0.0".to_owned();
    let cli_id = "path+file:///workspace/slip/crates/slip_cli#0.0.0".to_owned();
    let mut meta = WorkspaceMeta {
        target_directory: Some(PathBuf::from("/build/target")),
        workspace_default_members: vec![kiln_id.clone(), cli_id.clone()],
        packages: BTreeMap::new(),
    };
    meta.packages.insert(
        kiln_id.clone(),
        PackageMeta {
            id: kiln_id,
            name: "slip_kiln".to_owned(),
            version: "0.1.2-alpha.1+build".to_owned(),
            manifest_path: PathBuf::from("/workspace/slip/crates/slip_kiln/Cargo.toml"),
            authors: vec!["Alice".to_owned(), "Bob".to_owned()],
            description: Some("Kiln bridge".to_owned()),
            homepage: None,
            repository: Some("https://example.invalid/slip".to_owned()),
            license: Some("MIT OR Apache-2.0".to_owned()),
            features: BTreeMap::new(),
            targets: vec![
                TargetMeta {
                    name: "build-script-build".to_owned(),
                    kind: vec!["custom-build".to_owned()],
                    src_path: PathBuf::from("/workspace/slip/crates/slip_kiln/build.rs"),
                    test: false,
                    required_features: Vec::new(),
                },
                TargetMeta {
                    name: "slip_kiln".to_owned(),
                    kind: vec!["lib".to_owned()],
                    src_path: PathBuf::from("/workspace/slip/crates/slip_kiln/src/lib.rs"),
                    test: true,
                    required_features: Vec::new(),
                },
                TargetMeta {
                    name: "ranges".to_owned(),
                    kind: vec!["test".to_owned()],
                    src_path: PathBuf::from("/workspace/slip/crates/slip_kiln/tests/ranges.rs"),
                    test: true,
                    required_features: Vec::new(),
                },
            ],
        },
    );
    meta.packages.insert(
        cli_id.clone(),
        PackageMeta {
            id: cli_id.clone(),
            name: "slip_cli".to_owned(),
            version: "0.0.0".to_owned(),
            manifest_path: PathBuf::from("/workspace/slip/crates/slip_cli/Cargo.toml"),
            authors: Vec::new(),
            description: None,
            homepage: None,
            repository: None,
            license: None,
            features: BTreeMap::new(),
            targets: vec![
                TargetMeta {
                    name: "slip".to_owned(),
                    kind: vec!["bin".to_owned()],
                    src_path: PathBuf::from("/workspace/slip/crates/slip_cli/src/main.rs"),
                    test: true,
                    required_features: Vec::new(),
                },
                TargetMeta {
                    name: "cli".to_owned(),
                    kind: vec!["test".to_owned()],
                    src_path: PathBuf::from("/workspace/slip/crates/slip_cli/tests/cli.rs"),
                    test: true,
                    required_features: Vec::new(),
                },
            ],
        },
    );
    (meta, cli_id)
}

/// WP-206 Tests item 1 & SF5 & MF3: the artifact parser picks exactly the test
/// executables (`profile.test == true` and non-null `executable`) out of a
/// recorded Cargo JSON stream fixture, propagates `build-script-executed` `env`
/// (`SLIP_KILN_PIN`), omits compile-time-only `CARGO_*` vars, restricts
/// `CARGO_BIN_EXE_*` to integration tests, and cross-checks against metadata.
#[test]
fn wp206_artifact_parser_picks_exact_test_executables() {
    let fixture = include_str!("fixtures/cargo_test_no_run.jsonl");
    let parsed = test_runner::parse_cargo_messages(fixture).expect("fixture must parse");

    let exes: Vec<&str> = parsed.tests.iter().map(|t| t.executable.to_str().unwrap()).collect();
    assert_eq!(
        exes,
        [
            "/build/target/debug/deps/slip_kiln-aaaa1111",
            "/build/target/debug/deps/ranges-bbbb2222",
            "/build/target/debug/deps/slip-cccc3333",
            "/build/target/debug/deps/cli-dddd4444",
        ]
    );

    assert_eq!(
        parsed.bin_exes.get(&(
            "path+file:///workspace/slip/crates/slip_cli#0.0.0".to_owned(),
            "slip".to_owned()
        )),
        Some(&PathBuf::from("/build/target/debug/slip"))
    );
    assert_eq!(parsed.bin_exes.len(), 1, "example binaries are not bin_exes");
    assert_eq!(
        parsed.build_runs.get("path+file:///workspace/slip/crates/slip_kiln#0.0.0"),
        Some(&vec![test_runner::BuildScriptRun {
            out_dir: Some(PathBuf::from("/build/target/debug/build/slip_kiln-2222/out")),
            env: vec![("SLIP_KILN_PIN".to_owned(), "040bc36bf".to_owned())],
        }])
    );

    let (meta, _) = fixture_workspace_meta();

    let specs = test_runner::build_specs(
        &parsed,
        &meta,
        OsStr::new("/usr/bin/cargo"),
        Path::new("/workspace/slip"),
    )
    .unwrap();
    assert_eq!(specs.len(), 4);

    // SF5: check exact Cargo runtime environment.
    let ranges = &specs[1];
    assert_eq!(ranges.name, "ranges");
    assert_eq!(ranges.timing_key, "slip_kiln::test::ranges");
    assert_eq!(ranges.cwd, Some(PathBuf::from("/workspace/slip/crates/slip_kiln")));
    let env_map: BTreeMap<OsString, OsString> = ranges.env.iter().cloned().collect();
    assert_eq!(
        env_map.get(OsStr::new("CARGO_MANIFEST_DIR")),
        Some(&OsString::from("/workspace/slip/crates/slip_kiln"))
    );
    assert_eq!(env_map.get(OsStr::new("CARGO_PKG_NAME")), Some(&OsString::from("slip_kiln")));
    assert_eq!(env_map.get(OsStr::new("CARGO_PKG_VERSION_MAJOR")), Some(&OsString::from("0")));
    assert_eq!(env_map.get(OsStr::new("CARGO_PKG_VERSION_MINOR")), Some(&OsString::from("1")));
    assert_eq!(env_map.get(OsStr::new("CARGO_PKG_VERSION_PATCH")), Some(&OsString::from("2")));
    assert_eq!(env_map.get(OsStr::new("CARGO_PKG_VERSION_PRE")), Some(&OsString::from("alpha.1")));
    assert_eq!(env_map.get(OsStr::new("CARGO_PKG_AUTHORS")), Some(&OsString::from("Alice:Bob")));
    assert_eq!(
        env_map.get(OsStr::new("OUT_DIR")),
        Some(&OsString::from("/build/target/debug/build/slip_kiln-2222/out"))
    );
    assert_eq!(
        env_map.get(OsStr::new("SLIP_KILN_PIN")),
        Some(&OsString::from("040bc36bf")),
        "build-script rustc-env must be propagated"
    );
    assert!(
        !env_map.contains_key(OsStr::new("CARGO_CRATE_NAME")),
        "CARGO_CRATE_NAME is compile-time only"
    );
    assert!(
        !env_map.contains_key(OsStr::new("CARGO_TARGET_TMPDIR")),
        "CARGO_TARGET_TMPDIR is compile-time only"
    );

    // SF5: CARGO_BIN_EXE_* is set on integration test `cli` and absent on unit-test `slip`.
    let slip_unit = &specs[2];
    let slip_unit_env: BTreeMap<OsString, OsString> = slip_unit.env.iter().cloned().collect();
    assert!(
        !slip_unit_env.contains_key(OsStr::new("CARGO_BIN_EXE_slip")),
        "CARGO_BIN_EXE_* must not be set on unit-test binaries"
    );
    let cli = &specs[3];
    let cli_env: BTreeMap<OsString, OsString> = cli.env.iter().cloned().collect();
    assert_eq!(
        cli_env.get(OsStr::new("CARGO_BIN_EXE_slip")),
        Some(&OsString::from("/build/target/debug/slip"))
    );
}

/// MF3: metadata cross-check requires exact 1:1 match against `test: true`
/// targets for both default members and explicit `-p` sets.
#[test]
fn wp206_metadata_cross_check_rejects_missing_duplicate_and_extra() {
    let fixture = include_str!("fixtures/cargo_test_no_run.jsonl");
    let parsed = test_runner::parse_cargo_messages(fixture).expect("fixture must parse");
    let (meta, cli_id) = fixture_workspace_meta();
    let specs = test_runner::build_specs(
        &parsed,
        &meta,
        OsStr::new("/usr/bin/cargo"),
        Path::new("/workspace/slip"),
    )
    .unwrap();

    let expected = test_runner::verify_specs_match_metadata(&specs, &meta, &[]).unwrap();
    assert_eq!(expected.expected.len(), 4);
    assert!(expected.skipped_by_features.is_empty());
    assert!(
        test_runner::verify_specs_match_metadata(&specs, &meta, &["slip_kiln", "slip_cli"]).is_ok()
    );

    // Dropping one spec (M10 class) fails cross-check.
    let mut dropped = specs.clone();
    dropped.pop();
    let err = test_runner::verify_specs_match_metadata(&dropped, &meta, &[]).unwrap_err();
    assert!(err.contains("missing 1 test target"), "{err}");

    // Duplicate spec fails cross-check.
    let mut dup = specs.clone();
    dup.push(specs[0].clone());
    let err = test_runner::verify_specs_match_metadata(&dup, &meta, &[]).unwrap_err();
    assert!(err.contains("duplicate test target"), "{err}");

    // Extra unexpected spec fails cross-check.
    let mut extra = specs.clone();
    let mut bogus = specs[0].clone();
    bogus.target_key = Some(TargetKey {
        package_id: cli_id,
        name: "bogus".to_owned(),
        kind: vec!["test".to_owned()],
        src_path: PathBuf::from("/workspace/slip/crates/slip_cli/tests/bogus.rs"),
    });
    extra.push(bogus);
    let err = test_runner::verify_specs_match_metadata(&extra, &meta, &[]).unwrap_err();
    assert!(err.contains("unexpected test target"), "{err}");

    // Unknown selected package fails cross-check.
    let err =
        test_runner::verify_specs_match_metadata(&specs, &meta, &["no_such_crate"]).unwrap_err();
    assert!(err.contains("not found"), "{err}");
}

/// MF3: malformed JSON lines, incomplete test artifacts, failed build-finished,
/// bad cargo metadata, and 0 binaries all fail closed.
#[test]
fn wp206_parser_and_metadata_fail_closed() {
    // Malformed `{` line.
    assert!(test_runner::parse_cargo_messages("{not valid json\n").is_err());
    // Truncated JSON line.
    assert!(
        test_runner::parse_cargo_messages("{\"reason\":\"compiler-artifact\",\"package_id\":\n")
            .is_err()
    );
    // Non-JSON garbage line.
    assert!(test_runner::parse_cargo_messages("stray garbage\n").is_err());
    // Missing `reason`.
    assert!(test_runner::parse_cargo_messages("{\"foo\":1}\n").is_err());
    // `profile.test == true` with null executable.
    let null_exe = r#"{"reason":"compiler-artifact","package_id":"p#0","manifest_path":"/p/Cargo.toml","target":{"kind":["test"],"name":"t","src_path":"/p/tests/t.rs"},"profile":{"test":true},"executable":null}"#;
    assert!(test_runner::parse_cargo_messages(null_exe).is_err());
    // `profile.test == true` missing `target.src_path`.
    let no_src = r#"{"reason":"compiler-artifact","package_id":"p#0","manifest_path":"/p/Cargo.toml","target":{"kind":["test"],"name":"t"},"profile":{"test":true},"executable":"/bin/t"}"#;
    assert!(test_runner::parse_cargo_messages(no_src).is_err());
    // Missing `profile.test`.
    let no_profile = r#"{"reason":"compiler-artifact","package_id":"p#0","manifest_path":"/p/Cargo.toml","target":{"kind":["test"],"name":"t","src_path":"/p/tests/t.rs"},"executable":"/bin/t"}"#;
    assert!(test_runner::parse_cargo_messages(no_profile).is_err());
    // `build-finished` with `success: false`.
    assert!(
        test_runner::parse_cargo_messages(r#"{"reason":"build-finished","success":false}"#)
            .is_err()
    );

    // Malformed cargo metadata.
    assert!(test_runner::parse_metadata("{bad").is_err());
    assert!(test_runner::parse_metadata("{}").is_err());
    assert!(
        test_runner::parse_metadata(r#"{"packages":[{"id":"p","name":"p","version":"0.0.0","manifest_path":"/p/Cargo.toml"}]}"#)
            .is_err()
    );

    // 0 binaries passed to run_binaries MUST fail closed.
    let mut out = Vec::new();
    let summary = test_runner::run_binaries(Vec::new(), &Pool::none(), 2, None, &mut out);
    assert!(!summary.ok, "0 binaries must fail closed");
    assert_eq!(summary.binaries_run, 0);
}

/// MF1 / SF-C / SF-D: `N = min(SLIP_CI_JOBS (default 4), memory.max / SLIP_CI_EST_RSS_KB)`
/// (default `SLIP_CI_EST_RSS_KB` = 2 GiB, separate from kill cap `SLIP_TEST_RSS_CAP_KB`),
/// `SLIP_TEST_RSS_CAP_KB=0` and `SLIP_CI_EST_RSS_KB=0` mean no memory bound, and
/// adversarial variants across FIFO (0, 1, 4, 16 tokens) and non-FIFO modes.
#[test]
fn wp206_concurrency_formula_and_variants() {
    const GIB: u64 = 1 << 30;
    // Default: 16 GiB cgroup, unset SLIP_CI_EST_RSS_KB (2 GiB default) -> mem_cap=8, N=4.
    assert_eq!(
        test_runner::resolve_concurrency(None, None, None, Some(16 * GIB), 24).unwrap(),
        ConcurrencyLimit { max_parallel: 4, ci_jobs: 4, memory_cap: Some(8) }
    );
    // SLIP_CI_JOBS=1 and SLIP_CI_JOBS=2.
    assert_eq!(
        test_runner::resolve_concurrency(Some("1"), None, None, Some(16 * GIB), 24)
            .unwrap()
            .max_parallel,
        1
    );
    assert_eq!(
        test_runner::resolve_concurrency(Some("2"), None, None, Some(16 * GIB), 24)
            .unwrap()
            .max_parallel,
        2
    );
    // SF-D: a 6 GiB per-binary kill cap (`SLIP_TEST_RSS_CAP_KB`) is separate
    // from scheduling estimate (`SLIP_CI_EST_RSS_KB`, default 2 GiB), so N stays 4.
    let six_gib_kb = (6 * 1024 * 1024).to_string();
    assert_eq!(
        test_runner::resolve_concurrency(None, None, Some(&six_gib_kb), Some(16 * GIB), 24)
            .unwrap(),
        ConcurrencyLimit { max_parallel: 4, ci_jobs: 4, memory_cap: Some(8) }
    );
    // SF-D: explicit `SLIP_CI_EST_RSS_KB` tighter than `SLIP_CI_JOBS`: 16 GiB / 6 GiB = 2 < 4.
    assert_eq!(
        test_runner::resolve_concurrency(None, Some(&six_gib_kb), None, Some(16 * GIB), 24)
            .unwrap(),
        ConcurrencyLimit { max_parallel: 2, ci_jobs: 4, memory_cap: Some(2) }
    );
    // Even if SLIP_CI_JOBS=8, 16 GiB / 6 GiB estimate caps N at 2.
    assert_eq!(
        test_runner::resolve_concurrency(Some("8"), Some(&six_gib_kb), None, Some(16 * GIB), 24)
            .unwrap()
            .max_parallel,
        2
    );
    // Default 2 GiB estimate on a 6 GiB container caps N at 3.
    assert_eq!(
        test_runner::resolve_concurrency(None, None, None, Some(6 * GIB), 24).unwrap(),
        ConcurrencyLimit { max_parallel: 3, ci_jobs: 4, memory_cap: Some(3) }
    );
    // Estimate larger than cgroup memory still floors at 1.
    assert_eq!(
        test_runner::resolve_concurrency(None, Some("33554432"), None, Some(16 * GIB), 24)
            .unwrap()
            .max_parallel,
        1
    );
    // SF-C: `SLIP_TEST_RSS_CAP_KB=0` is accepted (no memory bound from the cap).
    assert_eq!(
        test_runner::resolve_concurrency(None, None, Some("0"), Some(16 * GIB), 24).unwrap(),
        ConcurrencyLimit { max_parallel: 4, ci_jobs: 4, memory_cap: Some(8) }
    );
    // SF-D: `SLIP_CI_EST_RSS_KB=0` disables the memory bound (`memory_cap = None`).
    assert_eq!(
        test_runner::resolve_concurrency(Some("6"), Some("0"), Some("0"), Some(4 * GIB), 24)
            .unwrap(),
        ConcurrencyLimit { max_parallel: 6, ci_jobs: 6, memory_cap: None }
    );
    // memory.max == "max" (None): unconstrained by memory.
    assert_eq!(
        test_runner::resolve_concurrency(None, Some(&six_gib_kb), None, None, 24).unwrap(),
        ConcurrencyLimit { max_parallel: 4, ci_jobs: 4, memory_cap: None }
    );
    // Small core count bounds default ci_jobs.
    assert_eq!(
        test_runner::resolve_concurrency(None, None, None, None, 2).unwrap().max_parallel,
        2
    );
    // Invalid SLIP_CI_JOBS (including 0) fails closed.
    for bad in ["", "   ", "0", "-2", "abc"] {
        assert!(
            test_runner::resolve_concurrency(Some(bad), None, None, Some(16 * GIB), 24).is_err(),
            "SLIP_CI_JOBS={bad:?} must fail"
        );
    }
    // Non-numeric SLIP_TEST_RSS_CAP_KB and SLIP_CI_EST_RSS_KB fail closed (0 is valid).
    for bad in ["", "   ", "-2", "abc"] {
        assert!(
            test_runner::resolve_concurrency(None, Some(bad), None, Some(16 * GIB), 24).is_err(),
            "SLIP_CI_EST_RSS_KB={bad:?} must fail"
        );
        assert!(
            test_runner::resolve_concurrency(None, None, Some(bad), Some(16 * GIB), 24).is_err(),
            "SLIP_TEST_RSS_CAP_KB={bad:?} must fail"
        );
    }
}

const CONCURRENCY_RUN_ENV: &str = "SLIP_CONCURRENCY_RUN";

fn next_concurrency_run_tag(tag: &str) -> String {
    static NEXT_RUN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let seq = NEXT_RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // test-scratch: atomic sequence: this process marker includes the invocation counter.
    format!("{tag}-{}-{seq}", std::process::id())
}

/// Counts live direct children of the current runner process that belong to
/// this exact concurrency run (`SLIP_CONCURRENCY_RUN=<run_tag>` in
/// `/proc/<pid>/environ`) by reading `/proc/self/task/*/children` (WP-263 FR2
/// F-2). Visible immediately from fork/exec time — never waits for the child to
/// write a mark file.
fn live_runner_children(run_tag: &str) -> usize {
    let needle = format!("{CONCURRENCY_RUN_ENV}={run_tag}");
    let mut pids = Vec::new();
    let tasks = std::fs::read_dir("/proc/self/task").expect("read the runner threads in /proc");
    for entry in tasks.flatten() {
        let Ok(text) = std::fs::read_to_string(entry.path().join("children")) else {
            continue;
        };
        for tok in text.split_ascii_whitespace() {
            if let Ok(pid) = tok.parse::<u32>()
                && let Ok(env) = std::fs::read(format!("/proc/{pid}/environ"))
                && env.split(|&byte| byte == 0).any(|entry| entry == needle.as_bytes())
            {
                pids.push(pid);
            }
        }
    }
    pids.sort_unstable();
    pids.dedup();
    pids.len()
}

/// Watches a gated wave through its file marks and an independent process census.
fn watch_concurrency_gates(
    launched_dir: &Path,
    active_dir: &Path,
    release_dir: &Path,
    ids: &[String],
    expected_cap: usize,
    run_tag: &str,
) -> usize {
    use std::collections::BTreeSet;

    // N-2 (WP-229 FR1): RAII guard ensures every remaining per-job FIFO is
    // opened and released if the watcher unwinds on panic, so
    // `run_binaries_with_options` can never hang on a failed assertion.
    struct GateReleaseGuard<'a> {
        release_dir: &'a Path,
        ids: &'a [String],
        released: BTreeSet<String>,
    }
    impl Drop for GateReleaseGuard<'_> {
        fn drop(&mut self) {
            for id in self.ids {
                if self.released.contains(id) {
                    continue;
                }
                let path = self.release_dir.join(id);
                let _ = std::thread::spawn(move || {
                    if let Ok(mut w) = OpenOptions::new().write(true).open(&path) {
                        let _ = w.write_all(b"go\n");
                    }
                });
            }
        }
    }

    let total = ids.len();
    let mut guard = GateReleaseGuard { release_dir, ids, released: BTreeSet::new() };
    let mut peak_observed = 0;
    let mut proc_peak = 0;

    let mut sample_live = || {
        let launched_n = std::fs::read_dir(launched_dir).unwrap().flatten().count();
        let proc_n = live_runner_children(run_tag);
        proc_peak = proc_peak.max(proc_n);
        launched_n.max(proc_n)
    };

    let active_ids = || -> Vec<String> {
        let mut list: Vec<String> = std::fs::read_dir(active_dir)
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        list.sort();
        list
    };

    while guard.released.len() < total {
        let remaining = total - guard.released.len();
        let want = expected_cap.min(remaining);
        // Wait up to 60s for `want` concurrent binaries to enter `active/`.
        let fill_deadline = Instant::now() + Duration::from_mins(1);
        let mut unreleased_active: Vec<String>;
        loop {
            let cur = active_ids();
            peak_observed = peak_observed.max(cur.len());
            unreleased_active = cur.into_iter().filter(|id| !guard.released.contains(id)).collect();
            if unreleased_active.len() >= want || Instant::now() >= fill_deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            unreleased_active.len() >= want,
            "hung waiting for {want} concurrent gated jobs (saw {}, released={:?}; 60s backstop)",
            unreleased_active.len(),
            guard.released
        );
        // Each child stays alive until its own FIFO is released. Sample once
        // the wave fills and again after the hold so a delayed extra child is
        // visible even before it writes either mark.
        peak_observed = peak_observed.max(sample_live());
        if remaining > expected_cap && peak_observed <= expected_cap {
            std::thread::sleep(Duration::from_millis(80));
            peak_observed = peak_observed.max(sample_live());
        }
        let victim = unreleased_active[0].clone();
        guard.released.insert(victim.clone());
        let mut w = OpenOptions::new().write(true).open(guard.release_dir.join(&victim)).unwrap();
        w.write_all(b"go\n").unwrap();
        drop(w);
        let exit_deadline = Instant::now() + Duration::from_mins(1);
        while active_dir.join(&victim).exists() {
            assert!(
                Instant::now() < exit_deadline,
                "hung waiting for released job {victim} to clear active mark (60s backstop)"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    assert!(
        proc_peak >= expected_cap.min(total),
        "{run_tag}: /proc observed only {proc_peak} children while the gates held up to {expected_cap}"
    );
    peak_observed
}

fn make_job_gates(dir: &Path, ids: &[String]) {
    let status = Command::new("mkfifo").args(ids.iter().map(|id| dir.join(id))).status().unwrap();
    assert!(status.success(), "mkfifo under {}", dir.display());
}

/// Shared explicit per-job FIFO barrier harness (WP-229 / WP-235 / WP-263):
/// guarantees exact concurrent overlap up to `expected_cap` and exposes any
/// scheduler exceeding `expected_cap`, with zero wall-clock overlap sleeps.
///
/// WP-263 FR2 F-2: counts live runner children directly from fork/exec via
/// `/proc/self/task/*/children` (filtered by `SLIP_CONCURRENCY_RUN=<run_tag>`)
/// in addition to `launched/$id` and `active/$id`, so even a child with a long
/// `pre_mark_delays_ms` sleep before writing ANY file is counted immediately
/// while the gated wave is held (killing `M3c+JD12all` / `M3c+JDall` / `M3c+JBall`
/// with zero false failures under `JBall` alone).
#[allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "explicit FIFO barrier watcher, fork-time child counter, and RAII release guard"
)]
fn run_gated_concurrency(
    f: &Fixture,
    tag: &str,
    ids: &[String],
    expected_cap: usize,
    pool: &Pool,
    max_parallel: usize,
    pre_mark_delays_ms: &[u64],
    post_launch_delays_ms: &[u64],
) -> (RunSummary, usize, usize) {
    let run_tag = next_concurrency_run_tag(tag);
    let launched = f.path(&format!("{tag}-launched"));
    let active = f.path(&format!("{tag}-active"));
    let peaks = f.path(&format!("{tag}-peaks"));
    let release = f.path(&format!("{tag}-release"));
    std::fs::create_dir_all(&launched).unwrap();
    std::fs::create_dir_all(&active).unwrap();
    std::fs::create_dir_all(&peaks).unwrap();
    std::fs::create_dir_all(&release).unwrap();

    make_job_gates(&release, ids);

    let probe = script(
        f,
        &format!("bin/probe-{tag}"),
        &format!(
            "set -eu\n\
             id=\"$1\"\n\
             pre_delay=\"${{2:-}}\"\n\
             post_delay=\"${{3:-}}\"\n\
             if [ -n \"$pre_delay\" ] && [ \"$pre_delay\" != 0 ]; then sleep \"$pre_delay\"; fi\n\
             lmark=\"{launched}/$id\"\n\
             : > \"$lmark\"\n\
             if [ -n \"$post_delay\" ] && [ \"$post_delay\" != 0 ]; then sleep \"$post_delay\"; fi\n\
             mark=\"{active}/$id\"\n\
             : > \"$mark\"\n\
             read -r _ < \"{release}/$id\"\n\
             set -- \"{launched}\"/*\n\
             printf '%s\\n' \"$#\" > \"{peaks}/$id\"\n\
             rm -f \"$lmark\" \"$mark\"\n\
             echo \"ok $id\"\n",
            launched = launched.display(),
            active = active.display(),
            peaks = peaks.display(),
            release = release.display(),
        ),
    );

    let fmt_ms = |ms: u64| -> String {
        if ms == 0 { "0".to_owned() } else { format!("{}.{:03}", ms / 1000, ms % 1000) }
    };

    let specs: Vec<BinarySpec> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let mut s = spec_for(&format!("{tag}{i}"), probe.clone());
            let pre_ms = pre_mark_delays_ms.get(i).copied().unwrap_or(0);
            let post_ms = post_launch_delays_ms.get(i).copied().unwrap_or(0);
            s.args = vec![
                OsString::from(id),
                OsString::from(fmt_ms(pre_ms)),
                OsString::from(fmt_ms(post_ms)),
            ];
            s.env.push((OsString::from(CONCURRENCY_RUN_ENV), OsString::from(&run_tag)));
            s
        })
        .collect();

    let (summary, watcher_peak) = std::thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            watch_concurrency_gates(&launched, &active, &release, ids, expected_cap, &run_tag)
        });
        let mut out = Vec::new();
        let mut opts = RunOptions::new(max_parallel, None);
        opts.scratch_base = Some(f.root());
        let summary = test_runner::run_binaries_with_options(specs, pool, &opts, &mut out);
        (summary, watcher.join().unwrap())
    });
    let probe_peak: usize = ids
        .iter()
        .map(|id| std::fs::read_to_string(peaks.join(id)).unwrap().trim().parse().unwrap())
        .max()
        .unwrap();
    (summary, probe_peak, watcher_peak)
}

/// MF1 critical regression test (Probe P7): 16-token FIFO with `max_parallel=4`
/// MUST NEVER exceed 4 concurrent binaries (previously ran 17!), and a 0-token
/// FIFO completes sequentially using the implicit token. Uses explicit per-job
/// FIFO barriers (WP-235: no ordering sleeps).
#[test]
fn wp206_mf1_fifo_16_and_0_tokens_respect_n() {
    let f = Fixture::empty("mf1-16tok");
    let (fifo, _hold) = mkfifo(&f, "js16.fifo", 16);
    let (pool, cap) =
        test_runner::resolve_pool(Some(&format!("--jobserver-auth=fifo:{}", fifo.display())), 4);
    assert_eq!(cap, 4);
    let ids16: Vec<String> = (0..12).map(|i| format!("p{i}")).collect();
    let (summary, probe_peak, watcher_peak) =
        run_gated_concurrency(&f, "tok16", &ids16, 4, &pool, cap, &[], &[]);
    assert!(summary.ok);
    assert_eq!(summary.binaries_run, 12);
    assert_fifo_tokens_returned(&pool, &fifo, 16);
    let max_seen = probe_peak.max(watcher_peak);
    assert!(
        max_seen <= 4,
        "16-token FIFO with N=4 must never exceed 4 concurrent binaries, saw {max_seen}"
    );
    assert_eq!(max_seen, 4, "expected 4-way parallel execution, saw {max_seen}");

    // 0-token FIFO still completes sequentially using implicit token.
    let (fifo0, _hold0) = mkfifo(&f, "js0.fifo", 0);
    let (pool0, cap0) =
        test_runner::resolve_pool(Some(&format!("--jobserver-auth=fifo:{}", fifo0.display())), 4);
    let ids0: Vec<String> = (0..3).map(|i| format!("z{i}")).collect();
    let (s0, probe_peak0, watcher_peak0) =
        run_gated_concurrency(&f, "tok0", &ids0, 1, &pool0, cap0, &[], &[]);
    assert!(s0.ok);
    assert_eq!(s0.binaries_run, 3);
    assert_eq!(probe_peak0.max(watcher_peak0), 1, "0-token FIFO must run sequentially");
    assert_eq!(jobserver::status(&fifo0).unwrap(), 0);
}

/// WP-263 item 4 permanent repro: staggering each probe's start by
/// `0.3 s * (index % 4)` broke the old `sleep 0.15` overlap check, whereas
/// explicit per-job FIFO barriers still deterministically observe `max_seen == 4`
/// for 16 tokens (`N=4`) and `1` for 0 tokens.
#[test]
fn wp206_mf1_fifo_16_staggered_starts_still_respect_n() {
    let f = Fixture::empty("mf1-16tok-stagger");
    let (fifo, _hold) = mkfifo(&f, "js16.fifo", 16);
    let (pool, cap) =
        test_runner::resolve_pool(Some(&format!("--jobserver-auth=fifo:{}", fifo.display())), 4);
    assert_eq!(cap, 4);
    let ids16: Vec<String> = (0..8).map(|i| format!("sp{i}")).collect();
    let (summary, probe_peak, watcher_peak) = run_gated_concurrency(
        &f,
        "stag16",
        &ids16,
        4,
        &pool,
        cap,
        &[],
        &[0, 300, 600, 900, 0, 300, 600, 900],
    );
    assert!(summary.ok);
    assert_eq!(summary.binaries_run, 8);
    assert_fifo_tokens_returned(&pool, &fifo, 16);
    let max_seen = probe_peak.max(watcher_peak);
    assert!(
        max_seen <= 4,
        "staggered 16-token FIFO with N=4 must never exceed 4 concurrent binaries, saw {max_seen}"
    );
    assert_eq!(
        max_seen, 4,
        "staggered 16-token FIFO must still reach 4-way overlap, saw {max_seen}"
    );

    let (fifo0, _hold0) = mkfifo(&f, "js0.fifo", 0);
    let (pool0, cap0) =
        test_runner::resolve_pool(Some(&format!("--jobserver-auth=fifo:{}", fifo0.display())), 4);
    let ids0: Vec<String> = (0..3).map(|i| format!("sz{i}")).collect();
    let (s0, probe_peak0, watcher_peak0) =
        run_gated_concurrency(&f, "stag0", &ids0, 1, &pool0, cap0, &[], &[0, 300, 600]);
    assert!(s0.ok);
    assert_eq!(s0.binaries_run, 3);
    assert_eq!(probe_peak0.max(watcher_peak0), 1, "staggered 0-token FIFO must run sequentially");
    assert_eq!(jobserver::status(&fifo0).unwrap(), 0);
}

/// WP-263 FR1 SF-1 + FR2 F-2 permanent repros (kills J1+M3a AND M3c with
/// pre-mark delays):
/// 1. J1-shaped post-launch jittered waves (`30 ms * (i % 4) + 20 ms * (i / 4)`).
/// 2. 200 ms wave-1 post-launch delay, longer than the 80 ms hold.
/// 3. Pre-mark delay (`pre_mark_delays_ms`): job 0 sleeps 150 ms before writing
///    any file (`launched/$id` or `active/$id`) and wave-1 sleeps 50 ms before
///    writing any mark; `/proc/self/task/*/children` counts the 5th forked child
///    immediately under M3c (`<` -> `<=`).
/// 4. Pre-mark delay on ALL jobs (`pre-mark-all`, `JBall` shape): passes cleanly
///    on the real runner (`max_seen == 4`) and fails immediately under M3c.
#[test]
fn wp206_mf1_fifo_16_jittered_waves_respect_n() {
    let f = Fixture::empty("mf1-16tok-j1");
    let (fifo, _hold) = mkfifo(&f, "js16.fifo", 16);
    let (pool, cap) =
        test_runner::resolve_pool(Some(&format!("--jobserver-auth=fifo:{}", fifo.display())), 4);
    assert_eq!(cap, 4);

    let cases: [(&str, [u64; 8], [u64; 8]); 4] = [
        ("j1-jitter", [0; 8], [0, 30, 60, 90, 20, 50, 80, 110]),
        ("wave1-200ms", [0; 8], [0, 0, 0, 0, 200, 200, 200, 200]),
        ("pre-mark-j0", [150, 0, 0, 0, 50, 50, 50, 50], [0; 8]),
        ("pre-mark-all", [120, 40, 80, 20, 120, 40, 80, 20], [0; 8]),
    ];

    for (tag, pre_delays, post_delays) in cases {
        let ids: Vec<String> = (0..pre_delays.len()).map(|i| format!("{tag}-p{i}")).collect();
        let (summary, probe_peak, watcher_peak) =
            run_gated_concurrency(&f, tag, &ids, 4, &pool, cap, &pre_delays, &post_delays);
        assert!(summary.ok, "{tag}");
        assert_eq!(summary.binaries_run, ids.len(), "{tag}");
        assert_fifo_tokens_returned(&pool, &fifo, 16);
        let max_seen = probe_peak.max(watcher_peak);
        assert!(
            max_seen <= 4,
            "{tag}: 16-token FIFO with N=4 must never exceed 4 concurrent binaries, saw {max_seen}"
        );
        assert_eq!(
            max_seen, 4,
            "{tag}: 16-token FIFO must still reach 4-way overlap, saw {max_seen}"
        );
    }
}

/// WP-206 Tests item 2 (and Mutation 2 kill): the scheduler runs at most N
/// binaries concurrently, both with `Pool::none()` and with a FIFO jobserver,
/// and returns every jobserver token on completion. Uses explicit per-job FIFO
/// barriers (WP-229) and fork-time `/proc/self/task/*/children` counting
/// (WP-263 FR2 F-2), including slow-exec pre-mark delays on `j0` and `f0`.
#[test]
#[allow(clippy::too_many_lines, reason = "explicit FIFO barrier harness for both pool modes")]
fn wp206_scheduler_respects_max_concurrency_and_jobserver_tokens() {
    let f = Fixture::empty("concurrency");
    let launched = f.path("launched");
    let active = f.path("active");
    let peaks = f.path("peaks");
    let release = f.path("release");
    std::fs::create_dir_all(&launched).unwrap();
    std::fs::create_dir_all(&active).unwrap();
    std::fs::create_dir_all(&peaks).unwrap();
    std::fs::create_dir_all(&release).unwrap();

    let probe = script(
        &f,
        "bin/probe",
        &format!(
            "set -eu\n\
             id=\"$1\"\n\
             pre_delay=\"${{2:-0}}\"\n\
             if [ \"$pre_delay\" != 0 ]; then sleep \"$pre_delay\"; fi\n\
             lmark=\"{launched}/$id\"\n\
             : > \"$lmark\"\n\
             mark=\"{active}/$id\"\n\
             : > \"$mark\"\n\
             read -r _ < \"{release}/$id\"\n\
             set -- \"{launched}\"/*\n\
             printf '%s\\n' \"$#\" > \"{peaks}/$id\"\n\
             rm -f \"$lmark\" \"$mark\"\n\
             echo \"ok $id\"\n",
            launched = launched.display(),
            active = active.display(),
            peaks = peaks.display(),
            release = release.display(),
        ),
    );

    // 1. Cap N = 2 without jobserver over 6 binaries (with a slow-exec
    //    pre-mark delay on `j0` per WP-263 FR2 F-2 variant probe).
    let run_tag1 = next_concurrency_run_tag("sched-none");
    let ids1: Vec<String> = (0..6).map(|i| format!("j{i}")).collect();
    make_job_gates(&release, &ids1);
    let specs: Vec<BinarySpec> = ids1
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let mut s = spec_for(&format!("job{i}"), probe.clone());
            let pre = if i == 0 { "0.5" } else { "0" };
            s.args = vec![OsString::from(id), OsString::from(pre)];
            s.env.push((OsString::from(CONCURRENCY_RUN_ENV), OsString::from(&run_tag1)));
            s
        })
        .collect();

    let (summary, watcher_peak) = std::thread::scope(|scope| {
        let watcher = scope
            .spawn(|| watch_concurrency_gates(&launched, &active, &release, &ids1, 2, &run_tag1));
        let mut out = Vec::new();
        let mut opts = RunOptions::new(2, None);
        opts.scratch_base = Some(f.root());
        let summary = test_runner::run_binaries_with_options(specs, &Pool::none(), &opts, &mut out);
        let peak = watcher.join().unwrap();
        (summary, peak)
    });
    assert!(summary.ok);
    assert_eq!(summary.binaries_run, 6);

    let max_seen: usize = ids1
        .iter()
        .map(|id| std::fs::read_to_string(peaks.join(id)).unwrap().trim().parse::<usize>().unwrap())
        .max()
        .unwrap();
    assert!(
        max_seen <= 2 && watcher_peak <= 2,
        "scheduler exceeded max_parallel=2: probe={max_seen}, watcher={watcher_peak}"
    );
    assert_eq!(max_seen, 2, "scheduler failed to run 2 binaries concurrently");
    assert_eq!(watcher_peak, 2, "watcher did not observe 2 binaries concurrently");

    // 2. FIFO jobserver with 1 pool token (+ 1 implicit = 2 concurrent), even
    //    when max_parallel is 8. Every token must be returned after completion
    //    including when one binary fails (with a slow-exec pre-mark delay on
    //    `f0` per WP-263 FR2 F-2 variant probe).
    let run_tag2 = next_concurrency_run_tag("sched-fifo");
    let (fifo, _fifo_hold) = mkfifo(&f, "jobserver.fifo", 1);
    let pool = Pool::from_fifo(&fifo).unwrap();
    let fail_probe = script(
        &f,
        "bin/fail-probe",
        &format!(
            "set -eu\n\
             id=\"$1\"\n\
             lmark=\"{launched}/$id\"\n\
             : > \"$lmark\"\n\
             mark=\"{active}/$id\"\n\
             : > \"$mark\"\n\
             read -r _ < \"{release}/$id\"\n\
             set -- \"{launched}\"/*\n\
             printf '%s\\n' \"$#\" > \"{peaks}/$id\"\n\
             rm -f \"$lmark\" \"$mark\"\n\
             exit 7\n",
            launched = launched.display(),
            active = active.display(),
            peaks = peaks.display(),
            release = release.display(),
        ),
    );

    let ids2: Vec<String> =
        ["f0", "ffail", "f1", "f2", "f3"].iter().map(|s| (*s).to_owned()).collect();
    make_job_gates(&release, &ids2);
    let mut fifo_specs: Vec<BinarySpec> = (0..4)
        .map(|i| {
            let mut s = spec_for(&format!("fjob{i}"), probe.clone());
            let pre = if i == 0 { "0.5" } else { "0" };
            s.args = vec![OsString::from(format!("f{i}")), OsString::from(pre)];
            s.env.push((OsString::from(CONCURRENCY_RUN_ENV), OsString::from(&run_tag2)));
            s
        })
        .collect();
    let mut failing = spec_for("ffail", fail_probe);
    failing.args = vec![OsString::from("ffail")];
    failing.env.push((OsString::from(CONCURRENCY_RUN_ENV), OsString::from(&run_tag2)));
    fifo_specs.insert(1, failing);

    let (summary, fifo_watcher_peak) = std::thread::scope(|scope| {
        let watcher = scope
            .spawn(|| watch_concurrency_gates(&launched, &active, &release, &ids2, 2, &run_tag2));
        let mut out = Vec::new();
        let mut opts = RunOptions::new(8, None);
        opts.scratch_base = Some(f.root());
        let summary = test_runner::run_binaries_with_options(fifo_specs, &pool, &opts, &mut out);
        let peak = watcher.join().unwrap();
        (summary, peak)
    });
    assert!(!summary.ok);
    assert_eq!(summary.binaries_run, 5);
    assert_fifo_tokens_returned(&pool, &fifo, 1);

    let fifo_max: usize = ids2
        .iter()
        .map(|id| std::fs::read_to_string(peaks.join(id)).unwrap().trim().parse::<usize>().unwrap())
        .max()
        .unwrap();
    assert!(
        fifo_max <= 2 && fifo_watcher_peak <= 2,
        "jobserver pool (1 implicit + 1 fifo) exceeded 2 concurrent: probe={fifo_max}, watcher={fifo_watcher_peak}"
    );
    assert_eq!(fifo_max, 2, "jobserver pool failed to run 2 binaries concurrently");
}

#[test]
fn wp206_fifo_return_barrier_settles_an_abandoned_read() {
    let f = Fixture::empty("fifo-return-barrier");
    let (fifo, mut hold) = mkfifo(&f, "jobserver.fifo", 0);
    let pool = Pool::from_fifo(&fifo).unwrap();
    let implicit = pool.try_acquire().unwrap();
    assert_eq!(implicit.kind(), Kind::Implicit);
    let (tx, rx) = std::sync::mpsc::channel();
    let obsolete = pool.request(move |token| {
        let _ = tx.send(token);
    });
    let deadline = Instant::now() + Duration::from_mins(1);
    while !pool.helper_is_reading() {
        assert!(Instant::now() < deadline, "the helper never started reading the empty FIFO");
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(obsolete);
    drop(implicit);
    assert!(pool.helper_is_reading());
    assert_eq!(pool.pending_count(), 0);
    assert!(matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected)));

    std::thread::scope(|scope| {
        let waiting_pool = &pool;
        let (done, finished) = std::sync::mpsc::channel::<()>();
        let replenish = scope.spawn(move || {
            while waiting_pool.pending_count() == 0 {
                if finished
                    .recv_timeout(Duration::from_millis(5))
                    .is_err_and(|error| error == std::sync::mpsc::RecvTimeoutError::Disconnected)
                {
                    break;
                }
            }
            hold.write_all(b"+").unwrap();
        });
        assert_fifo_tokens_returned(&pool, &fifo, 1);
        drop(done);
        replenish.join().unwrap();
    });
    assert!(!pool.helper_is_reading());
}

const SIG_PROBE_ENV: &str = "SLIP_TEST_RUNNER_SIG_PROBE";
const SIG_PROBE_DIR: &str = "SLIP_TEST_RUNNER_SIG_PROBE_DIR";
const SIG_PROBE_FIFO: &str = "SLIP_TEST_RUNNER_SIG_PROBE_FIFO";
const SIG_PROBE_SCRATCH: &str = "SLIP_TEST_RUNNER_SIG_PROBE_SCRATCH";

/// Re-executed helper test for MF2 / SF-A / O5 signal cleanup tests. No-op
/// unless `SLIP_TEST_RUNNER_SIG_PROBE` is set.
#[test]
fn wp206_signal_probe_entry() {
    let (Ok(mode), Some(dir)) = (std::env::var(SIG_PROBE_ENV), std::env::var_os(SIG_PROBE_DIR))
    else {
        return;
    };
    let dir = PathBuf::from(dir);
    let scratch_dir =
        std::env::var_os(SIG_PROBE_SCRATCH).map_or_else(|| dir.clone(), PathBuf::from);
    let pool = match std::env::var_os(SIG_PROBE_FIFO) {
        Some(p) if !p.is_empty() => Pool::from_fifo(Path::new(&p)).unwrap(),
        _ => Pool::none(),
    };
    let marker = format!("slip-runner-sig-{}", dir.file_name().unwrap().to_string_lossy());
    let specs: Vec<BinarySpec> = if mode == "race-finish" {
        let sleeper = dir.join("bin/sleeper");
        let fast = dir.join("bin/fast");
        let mut all = Vec::with_capacity(61);
        let mut anchor = spec_for("anchor0", sleeper);
        anchor.args = vec![OsString::from("anchor0"), OsString::from(&marker)];
        all.push(anchor);
        for i in 0..60 {
            let mut s = spec_for(&format!("fast{i}"), fast.clone());
            s.args = vec![OsString::from(format!("fast{i}")), OsString::from(&marker)];
            all.push(s);
        }
        all
    } else {
        let sleeper = dir.join("bin/sleeper");
        (0..4)
            .map(|i| {
                let mut s = spec_for(&format!("sleep{i}"), sleeper.clone());
                s.args = vec![OsString::from(format!("sleep{i}")), OsString::from(&marker)];
                s
            })
            .collect()
    };
    let mut out = Vec::new();
    let mut opts = RunOptions::new(4, None);
    opts.scratch_base = Some(&scratch_dir);
    let _ = test_runner::run_binaries_with_options(specs, &pool, &opts, &mut out);
}

fn pid_pgrp(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = stat.rsplit_once(") ")?.1;
    let mut fields = rest.split_ascii_whitespace();
    let _state = fields.next()?;
    let _ppid = fields.next()?;
    fields.next()?.parse().ok()
}

fn pid_alive_with_marker(pid: u32, marker: &str) -> bool {
    let proc_dir = PathBuf::from(format!("/proc/{pid}"));
    let cmdline = std::fs::read(proc_dir.join("cmdline")).unwrap_or_default();
    if !cmdline.split(|&byte| byte == 0).any(|arg| arg == marker.as_bytes()) {
        return false;
    }
    std::fs::read_to_string(proc_dir.join("stat")).is_ok_and(|stat| {
        stat.rsplit_once(") ").is_some_and(|(_, state)| !state.starts_with(['Z', 'X', 'x']))
    })
}

/// Kills any live marked sleeper processes recorded under `pids_dir` (and their
/// separate process groups, so inner `sleep 30` children also die) on unwind
/// (WP-263 FR1 N-2). Sends zero signals on passing paths where `assert_no_survivors`
/// already confirmed zero live marked PIDs.
struct SignalProbeCleanup {
    pids_dir: PathBuf,
    marker: String,
    child: Option<std::process::Child>,
}

impl Drop for SignalProbeCleanup {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.take()
            && matches!(c.try_wait(), Ok(None))
        {
            let _ = c.kill();
            let _ = c.wait();
        }
        // test-scratch: one case owner: the PID identifies the process or group this case checks.
        let own_pgrp = pid_pgrp(std::process::id());
        let Ok(rd) = std::fs::read_dir(&self.pids_dir) else {
            return;
        };
        let mut killed = Vec::new();
        for entry in rd.flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let Ok(pid) = text.trim().parse::<u32>() else {
                continue;
            };
            if !pid_alive_with_marker(pid, &self.marker) {
                continue;
            }
            if let Some(pg) = pid_pgrp(pid)
                && Some(pg) != own_pgrp
            {
                let _ = Command::new("kill")
                    .args(["-9", "--", &format!("-{pg}")])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            if pid_alive_with_marker(pid, &self.marker) {
                let _ = Command::new("kill")
                    .args(["-9", &pid.to_string()])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            killed.push(pid);
        }
        if !killed.is_empty() {
            let deadline = Instant::now() + Duration::from_secs(10);
            while killed.iter().any(|&p| pid_alive_with_marker(p, &self.marker))
                && Instant::now() < deadline
            {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

/// Waits for `child` to exit within `backstop`, killing and reaping it before
/// panicking if it hangs (WP-263 SF-1 sweep).
fn wait_child_bounded(
    child: &mut std::process::Child,
    backstop: Duration,
    msg: &str,
) -> std::process::ExitStatus {
    let deadline = Instant::now() + backstop;
    loop {
        if let Some(st) = child.try_wait().unwrap() {
            return st;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{msg}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "sets up probe scripts, waits on ready markers, sends signal, and verifies cleanup"
)]
fn run_signal_case(tag: &str, sig: i32, use_fifo: bool, mode: &str) {
    let f = Fixture::new(tag);
    let pids_dir = f.path("pids");
    let ready_dir = f.path("ready");
    let done_dir = f.path("done");
    let scratch_dir = f.path("scratch");
    std::fs::create_dir_all(&pids_dir).unwrap();
    std::fs::create_dir_all(&ready_dir).unwrap();
    std::fs::create_dir_all(&done_dir).unwrap();
    std::fs::create_dir_all(&scratch_dir).unwrap();
    let marker = format!("slip-runner-sig-{}", f.root().file_name().unwrap().to_string_lossy());

    // Each sleeper records its own PID and grandchild PID BEFORE touching its
    // ready marker so the parent never signals before both PIDs are recorded.
    let _sleeper = script(
        &f,
        "bin/sleeper",
        &format!(
            "id=\"$1\"\n\
             marker=\"$2\"\n\
             sh -c 'sleep 30' \"$marker\" &\n\
             gpid=$!\n\
             echo \"$$\" > \"{pids}/$id.pid\"\n\
             echo \"$gpid\" > \"{pids}/$id.gpid\"\n\
             : > \"{ready}/$id.ready\"\n\
             exec sh -c 'sleep 30' \"$marker\"\n",
            pids = pids_dir.display(),
            ready = ready_dir.display(),
        ),
    );

    if mode == "race-finish" {
        let _fast = script(
            &f,
            "bin/fast",
            &format!(
                "id=\"$1\"\n\
                 echo \"$$\" > \"{pids}/$id.pid\"\n\
                 sleep 0.03\n\
                 : > \"{done}/$id.done\"\n",
                pids = pids_dir.display(),
                done = done_dir.display(),
            ),
        );
    }

    let fifo_pair = if use_fifo { Some(mkfifo(&f, "sig.fifo", 4)) } else { None };
    let exe = std::env::current_exe().unwrap();
    let mut cmd = Command::new(&exe);
    cmd.args(["--exact", "wp206_signal_probe_entry", "--nocapture"])
        .current_dir(f.root())
        .env(SIG_PROBE_ENV, mode)
        .env(SIG_PROBE_DIR, f.root())
        .env(SIG_PROBE_SCRATCH, &scratch_dir)
        .env_remove("MAKEFLAGS")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if let Some((ref fifo, _)) = fifo_pair {
        cmd.env(SIG_PROBE_FIFO, fifo);
    } else {
        cmd.env_remove(SIG_PROBE_FIFO);
    }
    let mut probe_guard = SignalProbeCleanup {
        pids_dir: pids_dir.clone(),
        marker: marker.clone(),
        child: Some(cmd.spawn().unwrap()),
    };

    // Wait until all required binaries have explicitly signalled readiness
    // (and in race-finish mode, the anchor is live while fast jobs have begun
    // churning through spawns/completions, so the probe cannot finish early).
    let deadline = Instant::now() + Duration::from_mins(1);
    loop {
        if let Some(st) = probe_guard.child.as_mut().unwrap().try_wait().unwrap() {
            panic!("{tag}: probe exited prematurely with {st}");
        }
        let ready_count = std::fs::read_dir(&ready_dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "ready"))
            .count();
        let done_count = std::fs::read_dir(&done_dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "done"))
            .count();
        let fifo_taken = match &fifo_pair {
            Some((fifo, _)) => jobserver::status(fifo).unwrap() < 4,
            None => true,
        };
        let ready_ok = if mode == "race-finish" {
            ready_dir.join("anchor0.ready").exists() && done_count >= 2 && fifo_taken
        } else {
            ready_count >= 4 && fifo_taken
        };
        if ready_ok {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "{tag}: timed out waiting for binaries (ready={ready_count}, done={done_count})"
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    // Send signal to the probe process.
    let child_pid = probe_guard.child.as_ref().unwrap().id();
    let kill_ok =
        Command::new("kill").args([format!("-{sig}"), child_pid.to_string()]).status().unwrap();
    assert!(kill_ok.success());

    let status = wait_child_bounded(
        probe_guard.child.as_mut().unwrap(),
        Duration::from_mins(1),
        &format!("{tag}: probe hung after signal {sig} (60s backstop)"),
    );
    probe_guard.child = None;
    assert_eq!(
        status.signal(),
        Some(sig),
        "{tag}: expected termination by signal {sig}, got {status:?}"
    );

    // Every jobserver token must be back in the FIFO (0 leaked, 0 duplicated).
    if let Some((ref fifo, _)) = fifo_pair {
        let remaining = jobserver::status(fifo).unwrap();
        assert_eq!(
            remaining, 4,
            "{tag}: expected all 4 jobserver tokens returned, found {remaining}"
        );
    }

    // Give the OS a brief moment to finish reaping grandchildren, then verify
    // zero spawned children or grandchildren remain alive.
    assert_no_survivors(tag, sig, &pids_dir, &marker);

    // SF-E (kills O5): scratch base directory must be completely empty after signal.
    let leftovers: Vec<_> = std::fs::read_dir(&scratch_dir).unwrap().flatten().collect();
    assert!(leftovers.is_empty(), "{tag}: scratch dir not cleaned on signal {sig}: {leftovers:?}");
}

fn assert_no_survivors(tag: &str, sig: i32, pids_dir: &Path, marker: &str) {
    let reap_deadline = Instant::now() + Duration::from_mins(1);
    loop {
        let mut still_alive = Vec::new();
        for entry in std::fs::read_dir(pids_dir).unwrap().flatten() {
            if let Ok(text) = std::fs::read_to_string(entry.path())
                && let Ok(pid) = text.trim().parse::<u32>()
                && pid_alive_with_marker(pid, marker)
            {
                still_alive.push(pid);
            }
        }
        if still_alive.is_empty() {
            break;
        }
        assert!(
            Instant::now() < reap_deadline,
            "{tag}: child/grandchild PIDs survived signal {sig}: {still_alive:?}"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// MF2 & SF-A & SF-E (kills O5): SIGTERM, SIGINT, SIGHUP, and SIGQUIT mid-run
/// kill all children & grandchildren, return 100% of jobserver tokens, and
/// leave the scratch directory empty (both FIFO and non-FIFO modes, plus
/// finishing-right-at-SIGTERM race).
#[test]
fn wp206_signal_cleanup_returns_tokens_and_kills_children() {
    run_signal_case("mf2-sigterm-fifo", 15, true, "long");
    run_signal_case("mf2-sigint-fifo", 2, true, "long");
    run_signal_case("sfa-sighup-fifo", 1, true, "long");
    run_signal_case("sfa-sigquit-fifo", 3, true, "long");
    run_signal_case("mf2-sigterm-nofifo", 15, false, "long");
    run_signal_case("mf2-sigterm-race", 15, true, "race-finish");
}

/// WP-206 Tests item 3 (and Mutation 1 kill): a failing binary fails the step,
/// prints its buffered output, and all remaining binaries still run to
/// completion.
#[test]
fn wp206_failing_binary_fails_step_and_runs_remaining() {
    let f = Fixture::new("fail-continues");
    let markers = f.path("markers");
    std::fs::create_dir_all(&markers).unwrap();

    let ok_fast = script(
        &f,
        "bin/ok_fast",
        &format!("echo 'fast passed'\n: > '{}/ok_fast'\n", markers.display()),
    );
    let fail_now = script(
        &f,
        "bin/fail_now",
        &format!(
            "echo 'boom stdout'\necho 'boom stderr' >&2\n: > '{}/fail_now'\nexit 101\n",
            markers.display()
        ),
    );
    let ok_slow = script(
        &f,
        "bin/ok_slow",
        &format!("echo 'slow passed'\n: > '{}/ok_slow'\n", markers.display()),
    );

    let specs = vec![
        spec_for("ok_fast", ok_fast),
        spec_for("fail_now", fail_now),
        spec_for("ok_slow", ok_slow),
    ];

    let mut out = Vec::new();
    let mut opts = RunOptions::new(2, None);
    opts.scratch_base = Some(f.root());
    let summary = test_runner::run_binaries_with_options(specs, &Pool::none(), &opts, &mut out);
    let text = String::from_utf8(out).unwrap();

    assert!(!summary.ok, "step must fail when one binary fails: {text}");
    assert_eq!(summary.binaries_run, 3);
    assert_eq!(summary.failures.len(), 1);
    assert_eq!(summary.failures[0].0, "fail_now");
    assert_eq!(summary.failures[0].2, FailureReason::ExitCode(101));

    for name in ["ok_fast", "fail_now", "ok_slow"] {
        assert!(markers.join(name).exists(), "{name} did not run to completion");
    }
    assert!(text.contains("boom stdout"), "{text}");
    assert!(text.contains("boom stderr"), "{text}");
    assert!(text.contains("failed test binaries:"), "{text}");
    assert!(text.contains("exited with status 101"), "{text}");
}

/// WP-275 fix round 1 (review SF-3; spec/harness.md §2.1): the gate's
/// per-binary resident-memory cap. A binary whose resident memory with its
/// children's passes `rss_cap_kb` is killed and fails, naming the cap; the
/// memory here is held by a child of the binary (a shell starting
/// python3), so the sum over the tree is what counts. `xtask`'s own
/// binaries are exempt, a binary under the cap passes, and without a cap
/// nothing is sampled.
#[test]
fn wp275_the_gate_kills_a_binary_over_the_rss_cap() {
    let f = Fixture::new("wp275-rss-cap");
    // 256 MiB, written (so resident), held by a child of the shell.
    let grow = |secs: u32| {
        format!(
            "python3 -I -c 'import time; b = b\"x\" * (256 << 20); time.sleep({secs})'\necho done\n"
        )
    };
    let long = script(&f, "bin/grow", &grow(30));
    let exempt = script(&f, "bin/xtask-0123abcd", &grow(1));
    let short = script(&f, "bin/grow-short", &grow(1));
    let path: Vec<(OsString, OsString)> =
        std::env::var_os("PATH").map(|p| (OsString::from("PATH"), p)).into_iter().collect();
    let run = |specs: Vec<BinarySpec>, cap: Option<u64>| {
        let mut out = Vec::new();
        let mut opts = RunOptions::new(2, None);
        opts.scratch_base = Some(f.root());
        opts.base_env = &path;
        opts.rss_cap_kb = cap;
        let summary = test_runner::run_binaries_with_options(specs, &Pool::none(), &opts, &mut out);
        (summary, String::from_utf8(out).unwrap())
    };

    let started = Instant::now();
    let (summary, text) = run(
        vec![spec_for("grow", long.clone()), spec_for("xtask-0123abcd", exempt)],
        Some(64 * 1024),
    );
    assert!(started.elapsed() < Duration::from_secs(25), "the capped binary was not killed");
    assert!(!summary.ok, "{text}");
    assert_eq!(summary.failures.len(), 1, "{:?}\n{text}", summary.failures);
    let (name, _, reason) = &summary.failures[0];
    assert_eq!(name, "grow");
    assert!(
        matches!(reason, FailureReason::RssCap { rss_kb, cap_kb: 65536 } if *rss_kb > 65536),
        "{reason:?}"
    );
    assert!(text.contains("over SLIP_TEST_RSS_CAP_KB=65536"), "{text}");

    // Under a roomy cap, and with no cap (0 or none), it passes.
    for cap in [Some(1024 * 1024), Some(0), None] {
        let (summary, text) = run(vec![spec_for("grow-short", short.clone())], cap);
        assert!(summary.ok, "cap {cap:?}: {text}");
    }
}

/// WP-275 fix round 2 (re-check SF-3): the cap counts a child that left the
/// binary's process group (`setsid`; `slip`'s own workers start in their own
/// group), and its kill reaches that child too: every pid of the tree it
/// sampled, as `capped-run.sh` does, not only the binary's process group.
#[test]
fn wp275_the_cap_kills_a_child_in_its_own_session() {
    let f = Fixture::new("wp275-setsid");
    let pidfile = f.path("pid");
    let exe = script(
        &f,
        "bin/grow-setsid",
        &format!(
            "python3 -I -c 'import os, sys, time; os.setsid(); \
             open(sys.argv[1] + \".tmp\", \"w\").write(str(os.getpid())); \
             os.rename(sys.argv[1] + \".tmp\", sys.argv[1]); \
             b = b\"x\" * (256 << 20); time.sleep(40)' '{}' &\nwait\n",
            pidfile.display()
        ),
    );
    let path: Vec<(OsString, OsString)> =
        std::env::var_os("PATH").map(|p| (OsString::from("PATH"), p)).into_iter().collect();
    let mut out = Vec::new();
    let mut opts = RunOptions::new(1, None);
    opts.scratch_base = Some(f.root());
    opts.base_env = &path;
    opts.rss_cap_kb = Some(64 * 1024);
    let started = Instant::now();
    let summary = test_runner::run_binaries_with_options(
        vec![spec_for("grow-setsid", exe)],
        &Pool::none(),
        &opts,
        &mut out,
    );
    let pid: u32 = std::fs::read_to_string(&pidfile)
        .expect("the child wrote its pid before it grew")
        .trim()
        .parse()
        .unwrap();
    // The kill is SIGKILL; give the kernel a moment to reap.
    let alive = |pid: u32| {
        std::fs::read_to_string(format!("/proc/{pid}/status"))
            .is_ok_and(|s| !s.lines().any(|l| l.starts_with("State:") && l.contains("zombie")))
    };
    let until = Instant::now() + Duration::from_secs(5);
    while alive(pid) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    let survived = alive(pid);
    if survived {
        let _ = Command::new("kill").args(["-KILL", &pid.to_string()]).status();
    }
    let text = String::from_utf8_lossy(&out);
    assert!(
        started.elapsed() < Duration::from_secs(25),
        "the capped binary was not killed: {text}"
    );
    assert!(!summary.ok, "the binary over the cap passed: {text}");
    assert!(
        matches!(summary.failures[0].2, FailureReason::RssCap { .. }),
        "{:?}",
        summary.failures
    );
    assert!(!survived, "pid {pid} (setsid child, 256 MiB) outlived the cap's kill");
}

/// WP-275 fix rounds 1 and 2 (review FU; re-check N6): a binary given
/// `--exact` names (a part of a split binary) passes only when its libtest
/// summaries count as many tests as it was given, ignored ones included (a
/// part holding an `#[ignore]` test runs it as ignored, and must not fail
/// for it); none run, fewer run, or no summary at all fail.
#[test]
fn wp275_a_split_part_is_counted_against_its_names() {
    let f = Fixture::new("wp275-count");
    let summary = |passed: u32, ignored: u32| {
        format!(
            "echo 'test result: ok. {passed} passed; 0 failed; {ignored} ignored; 0 measured; 9 filtered out; finished in 0.00s'\n"
        )
    };
    let cases: Vec<(&str, String, Option<Option<usize>>)> = vec![
        ("all", summary(2, 0), None),
        ("one-ignored", summary(1, 1), None),
        ("all-ignored", summary(0, 2), None),
        // Two summaries (a doc-test-like second block) are added up.
        ("two-summaries", format!("{}{}", summary(1, 0), summary(0, 1)), None),
        ("none", summary(0, 0), Some(Some(0))),
        ("fewer", summary(1, 0), Some(Some(1))),
        ("no-summary", "echo running\n".to_owned(), Some(None)),
    ];
    let mut specs = Vec::new();
    for (name, body, _) in &cases {
        let mut spec = spec_for(name, script(&f, &format!("bin/{name}"), body));
        spec.expected_tests = Some(2);
        specs.push(spec);
    }
    let mut out = Vec::new();
    let mut opts = RunOptions::new(4, None);
    opts.scratch_base = Some(f.root());
    let summary = test_runner::run_binaries_with_options(specs, &Pool::none(), &opts, &mut out);
    let text = String::from_utf8_lossy(&out);
    let failed: BTreeMap<&str, &FailureReason> =
        summary.failures.iter().map(|(n, _, r)| (n.as_str(), r)).collect();
    for (name, _, want) in &cases {
        match (want, failed.get(name)) {
            (None, None) => {}
            (Some(ran), Some(FailureReason::TestCount { expected: 2, ran: got })) if got == ran => {
            }
            (want, got) => panic!("{name}: wanted {want:?}, got {got:?}\n{text}"),
        }
    }
    assert_eq!(
        test_runner::libtest_counted(
            b"test result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out\n"
        ),
        Some(2)
    );
    assert_eq!(test_runner::libtest_counted(b"running 0 tests\n"), None);
}

/// WP-206 Tests item 4 (M5 kill): a binary killed by a signal fails the step
/// and names the signal.
#[test]
fn wp206_signal_killed_binary_fails_step_and_names_signal() {
    let f = Fixture::new("signal-kill");
    let sigkill = script(&f, "bin/sigkill", "kill -9 $$\n");
    let sigterm = script(&f, "bin/sigterm", "kill -15 $$\n");

    let specs = vec![spec_for("sigkill", sigkill), spec_for("sigterm", sigterm)];
    let mut out = Vec::new();
    let mut opts = RunOptions::new(2, None);
    opts.scratch_base = Some(f.root());
    let summary = test_runner::run_binaries_with_options(specs, &Pool::none(), &opts, &mut out);
    let text = String::from_utf8(out).unwrap();

    assert!(!summary.ok, "{text}");
    assert_eq!(summary.binaries_run, 2);
    assert_eq!(summary.failures.len(), 2);
    assert!(
        summary.failures.iter().any(|(n, _, r)| n == "sigkill" && *r == FailureReason::Signal(9)),
        "{:?}",
        summary.failures
    );
    assert!(
        summary.failures.iter().any(|(n, _, r)| n == "sigterm" && *r == FailureReason::Signal(15)),
        "{:?}",
        summary.failures
    );
    assert!(text.contains("killed by signal 9 (SIGKILL)"), "{text}");
    assert!(text.contains("killed by signal 15 (SIGTERM)"), "{text}");
}

/// SF1 (M8 kill): spawn errors (missing binary, EACCES, ETXTBSY) fail the step
/// and name every failing binary.
#[test]
fn wp206_spawn_failures_fail_and_are_named() {
    let f = Fixture::new("spawn-fail");
    let missing = f.path("bin/missing");
    f.write("bin/noexec", "#!/bin/sh\nexit 0\n");
    let noexec = f.path("bin/noexec");
    std::fs::set_permissions(&noexec, std::fs::Permissions::from_mode(0o644)).unwrap();
    let busy = f.path("bin/busy");
    common::write_executable(&busy, "#!/bin/sh\nexit 0\n").unwrap();
    let writer = OpenOptions::new().write(true).open(&busy).unwrap();

    let mut out = Vec::new();
    let mut opts = RunOptions::new(3, None);
    opts.scratch_base = Some(f.root());
    let summary = test_runner::run_binaries_with_options(
        vec![spec_for("missing", missing), spec_for("noexec", noexec), spec_for("busy", busy)],
        &Pool::none(),
        &opts,
        &mut out,
    );
    drop(writer);
    let text = String::from_utf8(out).unwrap();

    assert!(!summary.ok, "{text}");
    assert_eq!(summary.binaries_run, 3);
    assert_eq!(summary.failures.len(), 3, "{:?}", summary.failures);
    for (name, _, reason) in &summary.failures {
        assert!(matches!(reason, FailureReason::Spawn(_)), "{name}: {reason:?}");
        assert!(text.contains(name), "{text}");
    }
}

/// SF1: runner resolution honours `CARGO_TARGET_<TRIPLE>_RUNNER`,
/// `.cargo/config.toml` (string, array, `cfg(...)`, exact-over-cfg), env
/// precedence over config, and fails closed on empty/missing/mismatched runners.
#[test]
fn wp206_runner_resolution_config_and_errors() {
    let f = Fixture::new("runner-res");
    let w1 = script(&f, "bin/w1", "exec \"$@\"\n");
    let w2 = script(&f, "bin/w2", "exec \"$@\"\n");
    let nonexec = f.path("bin/nonexec");
    f.write("bin/nonexec", "#!/bin/sh\n");
    std::fs::set_permissions(&nonexec, std::fs::Permissions::from_mode(0o644)).unwrap();

    let triple = "aarch64-unknown-linux-gnu";
    let var = test_runner::runner_env_var(triple);
    assert_eq!(var, "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER");

    let base_env = |extra: &[(&str, String)]| -> Vec<(OsString, OsString)> {
        let mut e = vec![
            (OsString::from("CARGO_BUILD_TARGET"), OsString::from(triple)),
            (
                OsString::from("PATH"),
                std::env::var_os("PATH").unwrap_or_else(|| OsString::from("/usr/bin:/bin")),
            ),
        ];
        for (k, v) in extra {
            e.push((OsString::from(k), OsString::from(v)));
        }
        e
    };

    // 1. No env, no config -> Ok(None).
    assert_eq!(test_runner::resolve_runner(f.root(), None, &base_env(&[])).unwrap(), None);

    // 2. `.cargo/config.toml` string form + cfg(...) form.
    f.write(
        ".cargo/config.toml",
        &format!("[target.'cfg(target_os = \"linux\")']\nrunner = \"{} --cfg\"\n", w1.display()),
    );
    assert_eq!(
        test_runner::resolve_runner(f.root(), None, &base_env(&[])).unwrap(),
        Some(vec![w1.clone().into_os_string(), OsString::from("--cfg")])
    );

    // 3. Exact triple array form overrides `cfg(...)` in the same file.
    f.write(
        ".cargo/config.toml",
        &format!(
            "[target.'cfg(unix)']\n\
             runner = \"{} --cfg\"\n\
             [target.{triple}]\n\
             runner = [\n  \"{}\",\n  \"--exact\",\n]\n",
            w1.display(),
            w2.display()
        ),
    );
    assert_eq!(
        test_runner::resolve_runner(f.root(), None, &base_env(&[])).unwrap(),
        Some(vec![w2.clone().into_os_string(), OsString::from("--exact")])
    );

    // 4. Env var overrides `.cargo/config.toml`.
    let env_with_runner = base_env(&[(&var, format!("{} --from-env", w1.display()))]);
    assert_eq!(
        test_runner::resolve_runner(f.root(), None, &env_with_runner).unwrap(),
        Some(vec![w1.clone().into_os_string(), OsString::from("--from-env")])
    );

    // 5. Empty env var fails closed.
    let err = test_runner::resolve_runner(f.root(), None, &base_env(&[(&var, "   ".into())]))
        .unwrap_err();
    assert!(err.contains("empty"), "{err}");

    // 6. Missing executable fails closed.
    let err = test_runner::resolve_runner(
        f.root(),
        None,
        &base_env(&[(&var, "/nonexistent/runner-xyz".into())]),
    )
    .unwrap_err();
    assert!(err.contains("not found"), "{err}");

    // 7. Non-executable file fails closed.
    let err = test_runner::resolve_runner(
        f.root(),
        None,
        &base_env(&[(&var, nonexec.display().to_string())]),
    )
    .unwrap_err();
    assert!(err.contains("not executable"), "{err}");

    // 8. Mismatched `CARGO_TARGET_<OTHER>_RUNNER` when active target has no runner fails closed.
    std::fs::remove_file(f.path(".cargo/config.toml")).unwrap();
    let err = test_runner::resolve_runner(
        f.root(),
        None,
        &base_env(&[("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER", w1.display().to_string())]),
    )
    .unwrap_err();
    assert!(err.contains("none matches target triple"), "{err}");

    // 9. Broken rustc while runner var is set fails closed.
    let bad_env = vec![
        (OsString::from("RUSTC"), OsString::from("/nonexistent/rustc")),
        (OsString::from(&var), w1.as_os_str().to_os_string()),
    ];
    let err = test_runner::resolve_runner(f.root(), None, &bad_env).unwrap_err();
    assert!(err.contains("target triple"), "{err}");

    // 10. Empty array in `.cargo/config.toml` fails closed.
    f.write(".cargo/config.toml", &format!("[target.{triple}]\nrunner = []\n"));
    assert!(test_runner::resolve_runner(f.root(), None, &base_env(&[])).is_err());
}

/// SF3: exits > 128 under a runner wrapper (such as `capped-run.sh`) decode as
/// the underlying signal and name it; normal exits and non-runner exits stay
/// `ExitCode`.
#[test]
fn wp206_runner_decodes_signal_exits_above_128() {
    let f = Fixture::new("sf3-runner-sig");
    // Simulates `capped-run.sh`: runs the binary and returns 128+sig as exit code.
    let wrapper = script(&f, "bin/wrap", "\"$@\"\nrc=$?\nexit $rc\n");
    let e137 = script(&f, "bin/e137", "exit 137\n");
    let e139 = script(&f, "bin/e139", "exit 139\n");
    let e143 = script(&f, "bin/e143", "exit 143\n");
    let e101 = script(&f, "bin/e101", "exit 101\n");

    let runner = vec![wrapper.into_os_string()];
    let mut out = Vec::new();
    let mut opts = RunOptions::new(4, Some(&runner));
    opts.scratch_base = Some(f.root());
    let s = test_runner::run_binaries_with_options(
        vec![
            spec_for("e137", e137.clone()),
            spec_for("e139", e139),
            spec_for("e143", e143),
            spec_for("e101", e101),
        ],
        &Pool::none(),
        &opts,
        &mut out,
    );
    let text = String::from_utf8(out).unwrap();
    assert!(!s.ok, "{text}");
    assert!(
        s.failures.iter().any(|(n, _, r)| {
            n == "e137" && *r == FailureReason::RunnerSignal { code: 137, signal: 9 }
        }),
        "{:?}",
        s.failures
    );
    assert!(
        s.failures.iter().any(|(n, _, r)| {
            n == "e139" && *r == FailureReason::RunnerSignal { code: 139, signal: 11 }
        }),
        "{:?}",
        s.failures
    );
    assert!(
        s.failures.iter().any(|(n, _, r)| {
            n == "e143" && *r == FailureReason::RunnerSignal { code: 143, signal: 15 }
        }),
        "{:?}",
        s.failures
    );
    assert!(
        s.failures.iter().any(|(n, _, r)| n == "e101" && *r == FailureReason::ExitCode(101)),
        "{:?}",
        s.failures
    );
    assert!(text.contains("SIGKILL") && text.contains("137"), "{text}");
    assert!(text.contains("SIGSEGV") && text.contains("139"), "{text}");
    assert!(text.contains("SIGTERM") && text.contains("143"), "{text}");

    // Without a runner, exit 137 stays ExitCode(137).
    let mut out2 = Vec::new();
    let mut opts2 = RunOptions::new(1, None);
    opts2.scratch_base = Some(f.root());
    let s2 = test_runner::run_binaries_with_options(
        vec![spec_for("e137", e137)],
        &Pool::none(),
        &opts2,
        &mut out2,
    );
    assert_eq!(s2.failures[0].2, FailureReason::ExitCode(137));
}

struct HeartbeatGateWriter {
    buf: Vec<u8>,
    gate: Option<PathBuf>,
}
impl HeartbeatGateWriter {
    fn release(&mut self) {
        if let Some(gate) = self.gate.take() {
            let _ = std::thread::spawn(move || {
                if let Ok(mut w) = OpenOptions::new().write(true).open(&gate) {
                    let _ = w.write_all(b"go\n");
                }
            });
        }
    }
}
impl std::io::Write for HeartbeatGateWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(data);
        if self.gate.is_some() && String::from_utf8_lossy(&self.buf).contains("still running (") {
            self.release();
        }
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
impl Drop for HeartbeatGateWriter {
    fn drop(&mut self) {
        self.release();
    }
}

fn tr_panic_message(payload: &(dyn std::any::Any + Send)) -> &str {
    payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
        .unwrap_or("")
}

fn tr_expect_panic_exact<T>(res: std::thread::Result<T>, expected: &str) {
    match res {
        Ok(_) => panic!("expected panic `{expected}`, but closure succeeded"),
        Err(payload) => {
            if tr_panic_message(&*payload) != expected {
                std::panic::resume_unwind(payload);
            }
        }
    }
}

fn tr_expect_panic_contains<T>(res: std::thread::Result<T>, expected: &str) {
    match res {
        Ok(_) => panic!("expected panic containing `{expected}`, but closure succeeded"),
        Err(payload) => {
            if !tr_panic_message(&*payload).contains(expected) {
                std::panic::resume_unwind(payload);
            }
        }
    }
}

fn proc_is_dead_u32(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| s.rsplit_once(") ").and_then(|(_, r)| r.chars().next()))
        .is_none_or(|c| matches!(c, 'Z' | 'X' | 'x'))
}

fn end_child_and_signal(mut child: std::process::Child) -> Option<i32> {
    if matches!(child.try_wait(), Ok(None)) {
        let _ = Command::new("kill").args(["-TERM", &child.id().to_string()]).status();
    }
    child.wait().unwrap().signal()
}

/// Independent fallback cleanup guard (WP-263 FR2 F-1 / F-4) placed *outside*
/// `catch_unwind` in tests of `HeartbeatCleanup`, `OrphanCleanup`, and
/// `SignalProbeCleanup`: scans `/proc` for ANY live process carrying `marker`
/// (even on early `?`/`unwrap` before a PID file is written, or when the guard
/// under test is mutated to a no-op / signal 0), unblocks `gate` if live,
/// sends `SIGKILL` to the process and its separate group, and waits for it to die.
struct FallbackMarkerCleanup {
    gate: Option<PathBuf>,
    marker: String,
}

impl Drop for FallbackMarkerCleanup {
    fn drop(&mut self) {
        // test-scratch: one case owner: the PID identifies the process or group this case checks.
        let own_pg = pid_pgrp(std::process::id());
        let Ok(rd) = std::fs::read_dir("/proc") else {
            return;
        };
        let mut live = Vec::new();
        for entry in rd.flatten() {
            let name = entry.file_name();
            let Some(pid_str) = name.to_str() else {
                continue;
            };
            if let Ok(pid) = pid_str.parse::<u32>()
                // test-scratch: one case owner: the PID identifies the process or group this case checks.
                && pid != std::process::id()
                && pid_alive_with_marker(pid, &self.marker)
            {
                live.push(pid);
            }
        }
        if live.is_empty() {
            return;
        }
        if let Some(gate) = &self.gate {
            let g = gate.clone();
            let _ = std::thread::spawn(move || {
                if let Ok(mut w) = OpenOptions::new().write(true).open(&g) {
                    let _ = w.write_all(b"go\n");
                }
            });
        }
        for &pid in &live {
            if !pid_alive_with_marker(pid, &self.marker) {
                continue;
            }
            if let Some(pg) = pid_pgrp(pid)
                && Some(pg) != own_pg
            {
                let _ = Command::new("kill")
                    .args(["-KILL", "--", &format!("-{pg}")])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            if pid_alive_with_marker(pid, &self.marker) {
                let _ = Command::new("kill")
                    .args(["-KILL", &pid.to_string()])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
        let dl = Instant::now() + Duration::from_secs(10);
        while live.iter().any(|&p| pid_alive_with_marker(p, &self.marker)) && Instant::now() < dl {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Calling-thread RAII cleanup for the heartbeat sub-test (WP-263 FR1 SF-2a +
/// FR2 F-4). If the backstop fires (e.g. under mutant H where no heartbeat is
/// printed and `HeartbeatGateWriter` inside the worker thread never drops),
/// this guard kills `bin/slow` directly with `SIGKILL` (verified by marker per
/// N-1; never sends signals on passing paths), waits for it to die, and joins
/// the worker thread once dead.
struct HeartbeatCleanup {
    pid_file: PathBuf,
    marker: String,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Drop for HeartbeatCleanup {
    fn drop(&mut self) {
        let mut target_dead = true;
        if let Ok(text) = std::fs::read_to_string(&self.pid_file)
            && let Ok(pid) = text.trim().parse::<u32>()
            && pid_alive_with_marker(pid, &self.marker)
        {
            // test-scratch: one case owner: the PID identifies the process or group this case checks.
            let own_pg = pid_pgrp(std::process::id());
            if let Some(pg) = pid_pgrp(pid)
                && Some(pg) != own_pg
            {
                let _ = Command::new("kill")
                    .args(["-9", "--", &format!("-{pg}")])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            if pid_alive_with_marker(pid, &self.marker) {
                let _ = Command::new("kill")
                    .args(["-9", &pid.to_string()])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            let deadline = Instant::now() + Duration::from_secs(2);
            while pid_alive_with_marker(pid, &self.marker) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            target_dead = !pid_alive_with_marker(pid, &self.marker);
        }
        if target_dead && let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

/// RAII cleanup for the orphaned-grandchild sub-test (WP-263 FR2 F-4 + N-1).
/// On passing paths, `release()` is called explicitly and the orphan exits
/// cleanly, so `Drop` sends zero signals. On unwind while the orphan is still
/// alive and carrying `marker`, `Drop` kills it directly with `SIGKILL`.
struct OrphanCleanup {
    gate: PathBuf,
    pid_file: PathBuf,
    marker: String,
    released: bool,
}

impl OrphanCleanup {
    fn release(&mut self) {
        if !self.released {
            self.released = true;
            let gate = self.gate.clone();
            let _ = std::thread::spawn(move || {
                if let Ok(mut w) = OpenOptions::new().write(true).open(&gate) {
                    let _ = w.write_all(b"go\n");
                }
            });
        }
    }
}

impl Drop for OrphanCleanup {
    fn drop(&mut self) {
        if let Ok(text) = std::fs::read_to_string(&self.pid_file)
            && let Ok(pid) = text.trim().parse::<u32>()
            && pid_alive_with_marker(pid, &self.marker)
        {
            let _ = Command::new("kill")
                .args(["-9", &pid.to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let deadline = Instant::now() + Duration::from_secs(2);
            while pid_alive_with_marker(pid, &self.marker) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

fn spawn_marked_reader(marker: &str) -> std::process::Child {
    use std::os::unix::process::CommandExt as _;

    let child = Command::new("sh")
        .args(["-c", "read -r _", marker])
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_mins(1);
    while !pid_alive_with_marker(child.id(), marker) {
        assert!(Instant::now() < deadline, "marked reader never started");
        std::thread::sleep(Duration::from_millis(5));
    }
    child
}

#[test]
fn wp206_fallback_marker_spares_a_foreign_marker_with_our_pid_as_prefix() {
    // test-scratch: one case owner: this marker identifies a child controlled by this case.
    let ours = format!("slip-fr3-fallback-{}", std::process::id());
    let mut other = spawn_marked_reader(&format!("{ours}7"));
    let pid = other.id();
    drop(FallbackMarkerCleanup { gate: None, marker: ours });
    drop(other.stdin.take());
    assert_eq!(other.wait().unwrap().signal(), None, "fallback killed foreign process {pid}");
}

#[test]
fn wp206_heartbeat_cleanup_spares_a_recycled_pid_with_a_foreign_marker() {
    let f = Fixture::empty("heartbeat-recycled-marker");
    // test-scratch: one case owner: this marker identifies a child controlled by this case.
    let ours = format!("slip-fr3-heartbeat-{}", std::process::id());
    let mut other = spawn_marked_reader(&format!("{ours}3"));
    let pid = other.id();
    let start_time = || {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        stat.rsplit_once(") ")?.1.split_ascii_whitespace().nth(19)?.parse::<u64>().ok()
    };
    let started = start_time().expect("the foreign reader has a start time");
    let pid_file = f.path("hb.pid");
    std::fs::write(&pid_file, pid.to_string()).unwrap();
    drop(HeartbeatCleanup { pid_file, marker: ours, worker: None });
    let after = start_time();
    drop(other.stdin.take());
    assert_eq!(other.wait().unwrap().signal(), None, "heartbeat killed foreign process {pid}");
    assert_eq!(after, Some(started), "the same reader should survive cleanup");
}

/// Runs the FIFO-gated heartbeat sub-test with calling-thread [`HeartbeatCleanup`]
/// so a missing heartbeat (mutant H) fails cleanly at `backstop` and leaves zero
/// stray `bin/slow` processes.
fn run_heartbeat_case(
    f: &Fixture,
    scratch: &Path,
    tag: &str,
    heartbeat: Duration,
    backstop: Duration,
) -> (RunSummary, String, PathBuf, String) {
    let hb_gate = f.path(&format!("{tag}.gate"));
    let hb_pid_file = f.path(&format!("{tag}.pid"));
    let st = Command::new("mkfifo").arg(&hb_gate).status().unwrap();
    assert!(st.success(), "mkfifo {tag}.gate");
    // test-scratch: one case owner: this marker identifies a child controlled by this case.
    let marker = format!("sf4-hb-{tag}-{}", std::process::id());
    let slow = script(
        f,
        &format!("bin/slow-{tag}"),
        &format!(
            "exec sh -c 'echo $$ > \"{pid}\"; read -r _ < \"{gate}\"; echo slow-ok' \"{marker}\"\n",
            pid = hb_pid_file.display(),
            gate = hb_gate.display(),
            marker = marker,
        ),
    );
    let mut cleanup =
        HeartbeatCleanup { pid_file: hb_pid_file.clone(), marker: marker.clone(), worker: None };
    let scratch_hb = scratch.to_path_buf();
    let hb_gate_for_thread = hb_gate.clone();
    let (tx_hb, rx_hb) = std::sync::mpsc::channel();
    cleanup.worker = Some(std::thread::spawn(move || {
        let mut writer = HeartbeatGateWriter { buf: Vec::new(), gate: Some(hb_gate_for_thread) };
        let mut opts_hb = RunOptions::new(1, None);
        opts_hb.scratch_base = Some(&scratch_hb);
        opts_hb.heartbeat = heartbeat;
        let s_hb = test_runner::run_binaries_with_options(
            vec![spec_for("slow", slow)],
            &Pool::none(),
            &opts_hb,
            &mut writer,
        );
        let buf = std::mem::take(&mut writer.buf);
        let _ = tx_hb.send((s_hb, buf));
    }));
    // Wait (60 s backstop) until `bin/slow` has started and written its PID
    // (or the worker already finished) before starting the `backstop` window.
    let start_deadline = Instant::now() + Duration::from_mins(1);
    let mut early = None;
    while !hb_pid_file.exists()
        || std::fs::read_to_string(&hb_pid_file).is_ok_and(|s| s.trim().is_empty())
    {
        if let Ok(res) = rx_hb.try_recv() {
            early = Some(res);
            break;
        }
        assert!(Instant::now() < start_deadline, "{tag}: bin/slow never started (60s backstop)");
        std::thread::sleep(Duration::from_millis(5));
    }
    let (s_hb, out_hb) = match early {
        Some(res) => res,
        None => rx_hb
            .recv_timeout(backstop)
            .expect("heartbeat sub-test hung (heartbeat never fired within backstop)"),
    };
    let text_hb = String::from_utf8(out_hb).unwrap();
    (s_hb, text_hb, hb_pid_file, marker)
}

/// SF4: file-backed stdout/stderr does not stall on orphaned grandchildren
/// holding fds, handles large (>256 KiB) output without pipe deadlock, cleans
/// up scratch files, and prints periodic heartbeats.
///
/// WP-235 + WP-263: structural liveness + explicit FIFO gate synchronisation
/// (zero wall-clock timing assertions or ordering sleeps) and marker-verified
/// RAII cleanup on unwind.
#[test]
#[allow(clippy::too_many_lines, reason = "four sequential SF4 checks with RAII gate cleanup")]
fn wp206_file_output_no_pipe_stall_large_output_and_heartbeat() {
    let f = Fixture::new("sf4-files");
    let scratch = f.path("scratch");
    std::fs::create_dir_all(&scratch).unwrap();

    let run_orphan_case = |tag: &str, before_parent_done: &str| {
        let orphan_gate = f.path(&format!("orphan-{tag}.gate"));
        let orphan_pid_file = f.path(&format!("orphan-{tag}.pid"));
        let st = Command::new("mkfifo").arg(&orphan_gate).status().unwrap();
        assert!(st.success(), "mkfifo orphan-{tag}.gate");
        // test-scratch: one case owner: this marker identifies a child controlled by this case.
        let orphan_marker = format!("sf4-orphan-{tag}-{}", std::process::id());
        let mut orphan_guard = OrphanCleanup {
            gate: orphan_gate.clone(),
            pid_file: orphan_pid_file.clone(),
            marker: orphan_marker.clone(),
            released: false,
        };
        let orphan = script(
            &f,
            &format!("bin/orphan-{tag}"),
            &format!(
                "sh -c 'echo $$ > \"{pid}\"; read -r _ < \"{gate}\"' \"{marker}\" &\n\
                 while [ ! -s \"{pid}\" ]; do :; done\n\
                 {before_parent_done}echo parent-done\n\
                 exit 0\n",
                pid = orphan_pid_file.display(),
                gate = orphan_gate.display(),
                marker = orphan_marker,
            ),
        );
        let scratch_for_thread = scratch.clone();
        let name = format!("orphan-{tag}");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let mut opts = RunOptions::new(1, None);
            opts.scratch_base = Some(&scratch_for_thread);
            let s = test_runner::run_binaries_with_options(
                vec![spec_for(&name, orphan)],
                &Pool::none(),
                &opts,
                &mut out,
            );
            let _ = tx.send((s, out));
        });
        let (s, out) = rx.recv_timeout(Duration::from_mins(1)).unwrap_or_else(|e| {
            panic!(
                "runner hung waiting for orphaned grandchild ({tag}) holding stdout/stderr (60s backstop): {e}"
            )
        });
        let text = String::from_utf8(out).unwrap();
        assert!(s.ok, "{tag}: {text}");
        assert!(text.contains("parent-done"), "{tag}: {text}");
        // Structural proof (zero wall-clock verdict): the grandchild is STILL
        // alive (not Z/X/x) and blocked on `orphan_gate` after
        // `run_binaries_with_options` already returned.
        let gpid: u32 = std::fs::read_to_string(&orphan_pid_file).unwrap().trim().parse().unwrap();
        assert!(
            pid_alive_with_marker(gpid, &orphan_marker),
            "{tag}: orphaned grandchild {gpid} should still be alive and blocked on gate when runner returned"
        );
        orphan_guard.release();
        let g_deadline = Instant::now() + Duration::from_mins(1);
        while pid_alive_with_marker(gpid, &orphan_marker) {
            assert!(Instant::now() < g_deadline, "{tag}: released orphan grandchild {gpid} hung");
            std::thread::sleep(Duration::from_millis(5));
        }
    };

    // 1. Orphaned grandchild holding stdout/stderr must NOT delay completion:
    // both an immediate parent and a slow parent (`sleep 4`, WP-263 item 3
    // repro exceeding the old 3 s clock verdict) must pass structurally.
    run_orphan_case("fast", "");
    run_orphan_case("slow-parent", "sleep 4\n");

    // 2. Large (> 256 KiB each on stdout and stderr) output never deadlocks.
    let big = script(
        &f,
        "bin/big",
        "python3 -c 'import sys; sys.stdout.write(\"A\" * 262144 + \"\\nOUT_END\\n\"); sys.stderr.write(\"B\" * 262144 + \"\\nERR_END\\n\")'\n",
    );
    let scratch_big = scratch.clone();
    let (tx_big, rx_big) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out_big = Vec::new();
        let mut opts_big = RunOptions::new(1, None);
        opts_big.scratch_base = Some(&scratch_big);
        let s_big = test_runner::run_binaries_with_options(
            vec![spec_for("big", big)],
            &Pool::none(),
            &opts_big,
            &mut out_big,
        );
        let _ = tx_big.send((s_big, out_big));
    });
    let (s_big, out_big) = rx_big
        .recv_timeout(Duration::from_mins(1))
        .expect("large output sub-test hung (possible pipe deadlock, 60s backstop)");
    let text_big = String::from_utf8(out_big).unwrap();
    assert!(s_big.ok);
    assert!(text_big.contains("OUT_END") && text_big.contains("ERR_END"));
    assert!(text_big.len() > 500_000);

    // 3. Periodic heartbeat prints elapsed and active binary names.
    // `slow` waits on `hb.gate`, which `HeartbeatGateWriter` releases as soon
    // as the runner writes `"still running ("` — guaranteeing a heartbeat fires
    // regardless of host load (WP-235: no ordering sleep), while calling-thread
    // `HeartbeatCleanup` ensures zero stray `bin/slow` on failure (WP-263 SF-2a).
    let (s_hb, text_hb, _, _) =
        run_heartbeat_case(&f, &scratch, "hb", Duration::from_millis(50), Duration::from_mins(1));
    assert!(s_hb.ok, "{text_hb}");
    assert!(
        text_hb.contains("still running (") && text_hb.contains("slow ("),
        "expected heartbeat line: {text_hb}"
    );

    // 4. Scratch directory cleaned up (zero leftover subdirs).
    let leftovers: Vec<_> = std::fs::read_dir(&scratch).unwrap().flatten().collect();
    assert!(leftovers.is_empty(), "leftover scratch dirs: {leftovers:?}");
}

/// WP-263 FR1 SF-2a + FR2 F-1/F-4/N-1 (kills R2-hb AND HB-sig0 with 0 strays):
/// 1. When the heartbeat never fires before the backstop expires (1-hour
///    interval, matching mutant H), calling-thread `HeartbeatCleanup` MUST kill
///    `bin/slow` on unwind. An independent `FallbackMarkerCleanup` outside
///    `catch_unwind` guarantees 0 stray processes even when `HeartbeatCleanup`
///    itself fails (e.g. under R2-hb or HB-sig0).
/// 2. N-1 safety: `HeartbeatCleanup` MUST spare an unrelated live process.
#[test]
fn wp206_heartbeat_cleanup_leaves_no_stray_process_on_unwind() {
    let f = Fixture::new("sf2a-hb-unwind");
    let scratch = f.path("scratch");
    std::fs::create_dir_all(&scratch).unwrap();
    let gate_file = f.path("hb-unwind.gate");
    let pid_file = f.path("hb-unwind.pid");
    // test-scratch: one case owner: this marker identifies a child controlled by this case.
    let marker = format!("sf4-hb-hb-unwind-{}", std::process::id());
    // Independent fallback guard declared AFTER `f` so even if `HeartbeatCleanup`
    // is mutated to a no-op (R2-hb) or signal 0 (HB-sig0), zero `bin/slow`
    // processes survive after our assertion fails.
    let _fallback = FallbackMarkerCleanup { gate: Some(gate_file), marker: marker.clone() };
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = run_heartbeat_case(
            &f,
            &scratch,
            "hb-unwind",
            Duration::from_hours(1),
            Duration::from_millis(200),
        );
    }));
    tr_expect_panic_contains(unwound, "heartbeat sub-test hung");
    let pid: u32 = std::fs::read_to_string(&pid_file)
        .expect("bin/slow must have recorded its PID before backstop fired")
        .trim()
        .parse()
        .unwrap();
    assert!(
        !pid_alive_with_marker(pid, &marker),
        "HeartbeatCleanup left stray bin/slow process {pid} alive after unwind"
    );

    // N-1 safety: unrelated live process (wrong marker) is spared.
    let other_pid_file = f.path("hb-other.pid");
    let other = Command::new("sleep")
        .arg("300")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let other_pid = other.id();
    let dl = Instant::now() + Duration::from_mins(1);
    while !std::fs::read(format!("/proc/{other_pid}/cmdline"))
        .is_ok_and(|b| b.starts_with(b"sleep\0"))
    {
        assert!(Instant::now() < dl, "other sleep never exec'd");
        std::thread::sleep(Duration::from_millis(5));
    }
    std::fs::write(&other_pid_file, other_pid.to_string()).unwrap();
    drop(HeartbeatCleanup {
        pid_file: other_pid_file,
        // test-scratch: one case owner: this marker identifies a child controlled by this case.
        marker: format!("unrelated-hb-marker-{}", std::process::id()),
        worker: None,
    });
    assert_eq!(
        end_child_and_signal(other),
        Some(15),
        "HeartbeatCleanup SIGKILLed unrelated process {other_pid}"
    );
}

/// WP-263 FR2 Class F-1 variant probe: even when a test panics early via
/// `unwrap()` BEFORE reaching any assertion or reading its PID file, an
/// independent `FallbackMarkerCleanup` still kills the blocked child so zero
/// strays survive.
#[test]
fn wp206_fallback_cleanup_kills_stray_on_early_panic_before_assertion() {
    let f = Fixture::new("fr2-f1-early-unwrap");
    let gate = f.path("early.gate");
    let st = Command::new("mkfifo").arg(&gate).status().unwrap();
    assert!(st.success(), "mkfifo early.gate");
    // test-scratch: one case owner: this marker identifies a child controlled by this case.
    let marker = format!("sf4-early-unwrap-{}", std::process::id());
    let pid_file = f.path("early.pid");
    let child_script = script(
        &f,
        "bin/early-blocked",
        &format!(
            "exec sh -c 'echo $$ > \"{pid}\"; read -r _ < \"{gate}\"' \"{marker}\"\n",
            pid = pid_file.display(),
            gate = gate.display(),
            marker = marker,
        ),
    );
    let mut handle = Command::new(&child_script)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let dl = Instant::now() + Duration::from_mins(1);
    let pid: u32 = loop {
        if let Ok(s) = std::fs::read_to_string(&pid_file)
            && let Ok(p) = s.trim().parse::<u32>()
            && pid_alive_with_marker(p, &marker)
        {
            break p;
        }
        assert!(Instant::now() < dl, "early-blocked child never started");
        std::thread::sleep(Duration::from_millis(10));
    };
    let gate_for_guard = gate.clone();
    let marker_for_guard = marker.clone();
    let missing_file = f.path("does-not-exist.txt");
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _fallback =
            FallbackMarkerCleanup { gate: Some(gate_for_guard), marker: marker_for_guard };
        let _ = std::fs::read_to_string(&missing_file).expect("early unwrap before assertion");
    }));
    tr_expect_panic_contains(unwound, "early unwrap before assertion");
    let _ = handle.wait();
    assert!(
        !pid_alive_with_marker(pid, &marker),
        "FallbackMarkerCleanup left stray process {pid} alive after early unwrap"
    );
}

/// WP-263 FR2 F-4 + N-1 (kills `OrphanCleanup` signal-0 / no-op mutants with 0
/// strays): `OrphanCleanup::drop` MUST kill a live marked orphan on unwind and
/// MUST spare an unrelated live process (wrong marker).
#[test]
fn wp206_orphan_cleanup_kills_on_unwind_and_spares_unrelated() {
    let f = Fixture::new("fr2-f4-orphan-cleanup");
    let gate = f.path("orphan.gate");
    let pid_file = f.path("orphan.pid");
    let st = Command::new("mkfifo").arg(&gate).status().unwrap();
    assert!(st.success(), "mkfifo orphan.gate");
    // test-scratch: one case owner: this marker identifies a child controlled by this case.
    let marker = format!("sf4-oc-unwind-{}", std::process::id());
    let _fallback = FallbackMarkerCleanup { gate: Some(gate.clone()), marker: marker.clone() };
    let orphan_script = script(
        &f,
        "bin/orphan-unwind",
        &format!(
            "exec sh -c 'echo $$ > \"{pid}\"; read -r _ < \"{gate}\"' \"{marker}\"\n",
            pid = pid_file.display(),
            gate = gate.display(),
            marker = marker,
        ),
    );
    let mut handle = Command::new(&orphan_script)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let dl = Instant::now() + Duration::from_mins(1);
    let pid: u32 = loop {
        if let Ok(s) = std::fs::read_to_string(&pid_file)
            && let Ok(p) = s.trim().parse::<u32>()
            && pid_alive_with_marker(p, &marker)
        {
            break p;
        }
        assert!(Instant::now() < dl, "orphan-unwind never started");
        std::thread::sleep(Duration::from_millis(10));
    };
    let gate_inner = gate.clone();
    let pf_inner = pid_file.clone();
    let marker_inner = marker.clone();
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _guard = OrphanCleanup {
            gate: gate_inner,
            pid_file: pf_inner,
            marker: marker_inner,
            released: false,
        };
        panic!("orphan unwind");
    }));
    tr_expect_panic_exact(unwound, "orphan unwind");
    let dead = !pid_alive_with_marker(pid, &marker);
    if !dead {
        let _ = handle.kill();
    }
    let _ = handle.wait();
    assert!(dead, "OrphanCleanup left marked orphan {pid} alive after unwind");

    // N-1 safety: unrelated live process (wrong marker) is spared.
    let other_pid_file = f.path("oc-other.pid");
    let other = Command::new("sleep")
        .arg("300")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let other_pid = other.id();
    let dl2 = Instant::now() + Duration::from_mins(1);
    while !std::fs::read(format!("/proc/{other_pid}/cmdline"))
        .is_ok_and(|b| b.starts_with(b"sleep\0"))
    {
        assert!(Instant::now() < dl2, "other sleep never exec'd");
        std::thread::sleep(Duration::from_millis(5));
    }
    std::fs::write(&other_pid_file, other_pid.to_string()).unwrap();
    drop(OrphanCleanup {
        gate,
        pid_file: other_pid_file,
        // test-scratch: one case owner: this marker identifies a child controlled by this case.
        marker: format!("unrelated-oc-marker-{}", std::process::id()),
        released: false,
    });
    assert_eq!(
        end_child_and_signal(other),
        Some(15),
        "OrphanCleanup SIGKILLed unrelated process {other_pid}"
    );
}

struct ProbeSleeper {
    leader: std::process::Child,
    inner: Option<u32>,
}

impl Drop for ProbeSleeper {
    fn drop(&mut self) {
        // Keep the group leader unreaped until the group signal has been sent,
        // so its PID cannot be recycled even if the guard under test killed it.
        let group = self.leader.id();
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{group}")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = self.leader.wait();
        if let Some(inner) = self.inner {
            let _ = wait_for_probe_sleep_to_exit(inner);
        }
    }
}

fn wait_for_probe_sleep_to_exit(pid: u32) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !proc_is_dead_u32(pid) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    proc_is_dead_u32(pid)
}

fn spawn_probe_sleeper(f: &Fixture, pids_dir: &Path, marker: &str) -> ProbeSleeper {
    use std::os::unix::process::CommandExt as _;

    let inner_file = f.path("inner-sleep.pid");
    let sleeper = script(
        f,
        "bin/sleeper",
        &format!(
            "exec sh -c 'echo $$ > \"{pids}/s.pid\"; sleep 300 & echo $! > \"{inner}\"; wait' \"{marker}\"\n",
            pids = pids_dir.display(),
            inner = inner_file.display(),
        ),
    );
    let leader = Command::new(sleeper)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut sleeper = ProbeSleeper { leader, inner: None };
    let group = sleeper.leader.id();
    let deadline = Instant::now() + Duration::from_mins(1);
    loop {
        if let Ok(text) = std::fs::read_to_string(&inner_file)
            && let Ok(pid) = text.trim().parse::<u32>()
            && pid_pgrp(pid) == Some(group)
            && std::fs::read(format!("/proc/{pid}/cmdline"))
                .is_ok_and(|args| args == b"sleep\x00300\0")
        {
            sleeper.inner = Some(pid);
            return sleeper;
        }
        assert!(Instant::now() < deadline, "sleeper never started");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// WP-263 FR2 F-4. The signal cleanup guard must kill the marked sleeper's
/// group, including its unmarked `sleep 300` child.
#[test]
fn wp206_signal_probe_cleanup_kills_the_sleepers_children() {
    let f = Fixture::empty("fr2-f4-n2-inner");
    let pids_dir = f.path("pids");
    std::fs::create_dir_all(&pids_dir).unwrap();
    // test-scratch: one case owner: this marker identifies a child controlled by this case.
    let marker = format!("slip-fr2-f4-sleeper-{}", std::process::id());
    let sleeper = spawn_probe_sleeper(&f, &pids_dir, &marker);
    let group = sleeper.leader.id();
    let inner = sleeper.inner.unwrap();
    let stub = Command::new("sh")
        .args(["-c", "trap '' TERM; read -r _"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut guard = SignalProbeCleanup { pids_dir, marker: marker.clone(), child: Some(stub) };
        let _ =
            wait_child_bounded(guard.child.as_mut().unwrap(), Duration::from_millis(100), "hung");
    }));
    tr_expect_panic_exact(unwound, "hung");
    let inner_dead = wait_for_probe_sleep_to_exit(inner);
    assert!(!pid_alive_with_marker(group, &marker));
    assert!(inner_dead, "SignalProbeCleanup left the sleeper's child `sleep 300` ({inner}) alive");
}

/// WP-263 FR2 Class N-1 variant probe: `SignalProbeCleanup` MUST spare an
/// unrelated live process whose PID appears in `pids_dir` without matching the
/// per-test marker.
#[test]
fn wp206_signal_probe_cleanup_spares_unrelated_pid() {
    let f = Fixture::new("fr2-n1-sig-unrelated");
    let pids_dir = f.path("pids");
    std::fs::create_dir_all(&pids_dir).unwrap();
    let other = Command::new("sleep")
        .arg("300")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let other_pid = other.id();
    let dl = Instant::now() + Duration::from_mins(1);
    while !std::fs::read(format!("/proc/{other_pid}/cmdline"))
        .is_ok_and(|b| b.starts_with(b"sleep\0"))
    {
        assert!(Instant::now() < dl, "other sleep never exec'd");
        std::thread::sleep(Duration::from_millis(5));
    }
    std::fs::write(pids_dir.join("other.pid"), other_pid.to_string()).unwrap();
    drop(SignalProbeCleanup {
        pids_dir,
        // test-scratch: one case owner: this marker identifies a child controlled by this case.
        marker: format!("unrelated-sig-marker-{}", std::process::id()),
        child: None,
    });
    assert_eq!(
        end_child_and_signal(other),
        Some(15),
        "SignalProbeCleanup SIGKILLed unrelated process {other_pid}"
    );
}

/// WP-263 FR1 N-2 (permanent non-`zz` regression test): when `wait_child_bounded`
/// times out on a child ignoring `SIGTERM`, it kills and reaps the child AND
/// `SignalProbeCleanup` kills any marked sleeper process groups on unwind.
#[test]
fn wp206_wait_child_bounded_kills_child_and_sleepers_on_timeout() {
    let f = Fixture::empty("n2-wait-bounded");
    let pids_dir = f.path("pids");
    std::fs::create_dir_all(&pids_dir).unwrap();
    // test-scratch: one case owner: this marker identifies a child controlled by this case.
    let marker = format!("slip-n2-sleeper-{}", std::process::id());
    let sleeper = spawn_probe_sleeper(&f, &pids_dir, &marker);
    let sleeper_pid = sleeper.leader.id();
    let inner_pid = sleeper.inner.unwrap();

    let stub_gate = f.path("stub.gate");
    let st = Command::new("mkfifo").arg(&stub_gate).status().unwrap();
    assert!(st.success(), "mkfifo stub.gate");
    // test-scratch: one case owner: this marker identifies a child controlled by this case.
    let stub_marker = format!("slip-n2-probe-{}", std::process::id());
    let stub = Command::new("sh")
        .args([
            "-c",
            &format!("trap '' TERM; read -r _ < \"{}\"", stub_gate.display()),
            &stub_marker,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stub_pid = stub.id();

    let pids_for_guard = pids_dir.clone();
    let marker_for_guard = marker.clone();
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let mut guard = SignalProbeCleanup {
            pids_dir: pids_for_guard,
            marker: marker_for_guard,
            child: Some(stub),
        };
        let _ = wait_child_bounded(
            guard.child.as_mut().unwrap(),
            Duration::from_millis(150),
            "n2 probe hung",
        );
    }));
    tr_expect_panic_exact(unwound, "n2 probe hung");
    assert!(
        !pid_alive_with_marker(stub_pid, &stub_marker),
        "wait_child_bounded left hung child {stub_pid} alive"
    );
    assert!(
        !pid_alive_with_marker(sleeper_pid, &marker),
        "SignalProbeCleanup left marked sleeper {sleeper_pid} alive after unwind"
    );
    let inner_dead = wait_for_probe_sleep_to_exit(inner_pid);
    drop(sleeper);
    assert!(proc_is_dead_u32(inner_pid), "fallback group cleanup left sleeper {inner_pid} alive");
    assert!(inner_dead, "SignalProbeCleanup left `sleep 300` ({inner_pid}) alive after timeout");
}

/// WP-206 Tests item 5: the verdict and per-binary failure set do not depend
/// on scheduling order or timing file contents, and `slip-ci-times.json`
/// round-trips and ignores corruption.
#[test]
fn wp206_verdict_is_order_independent_and_times_file_works() {
    let f = Fixture::new("order-indep");
    let pass_a = script(&f, "bin/pass_a", "echo a\n");
    let pass_b = script(&f, "bin/pass_b", "echo b\n");
    let fail_c = script(&f, "bin/fail_c", "echo c >&2\nexit 1\n");

    let base =
        vec![spec_for("pass_a", pass_a), spec_for("pass_b", pass_b), spec_for("fail_c", fail_c)];

    let mut times_fwd = BTreeMap::new();
    times_fwd.insert("pkg::test::pass_a".to_owned(), 100.0);
    times_fwd.insert("pkg::test::pass_b".to_owned(), 50.0);
    times_fwd.insert("pkg::test::fail_c".to_owned(), 1.0);

    let mut times_rev = BTreeMap::new();
    times_rev.insert("pkg::test::fail_c".to_owned(), 100.0);
    times_rev.insert("pkg::test::pass_b".to_owned(), 50.0);
    times_rev.insert("pkg::test::pass_a".to_owned(), 1.0);

    let mut s1 = base.clone();
    test_runner::order_longest_first(&mut s1, &times_fwd);
    assert_eq!(
        s1.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["pass_a", "pass_b", "fail_c"]
    );

    let mut s2 = base;
    test_runner::order_longest_first(&mut s2, &times_rev);
    assert_eq!(
        s2.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["fail_c", "pass_b", "pass_a"]
    );

    let mut opts = RunOptions::new(2, None);
    opts.scratch_base = Some(f.root());
    let mut out1 = Vec::new();
    let r1 = test_runner::run_binaries_with_options(s1, &Pool::none(), &opts, &mut out1);
    let mut out2 = Vec::new();
    let r2 = test_runner::run_binaries_with_options(s2, &Pool::none(), &opts, &mut out2);

    assert_eq!(r1.ok, r2.ok);
    assert!(!r1.ok);
    assert_eq!(r1.binaries_run, r2.binaries_run);
    let norm = |r: &RunSummary| -> BTreeMap<String, Option<FailureReason>> {
        r.results.iter().map(|x| (x.name.clone(), x.failure.clone())).collect()
    };
    assert_eq!(norm(&r1), norm(&r2));

    // Timing file save/load/merge + corrupt resilience.
    let times_path = f.path(test_runner::TIMES_FILE);
    assert!(test_runner::load_times(&times_path).is_empty());
    test_runner::save_times(&times_path, &times_fwd);
    let loaded = test_runner::load_times(&times_path);
    assert_eq!(loaded.get("pkg::test::pass_a"), Some(&100.0));

    let mut extra = BTreeMap::new();
    extra.insert("pkg::test::other".to_owned(), 12.345);
    test_runner::save_times(&times_path, &extra);
    let merged = test_runner::load_times(&times_path);
    assert_eq!(merged.get("pkg::test::pass_a"), Some(&100.0));
    assert_eq!(merged.get("pkg::test::other"), Some(&12.345));

    std::fs::write(&times_path, b"{not valid json").unwrap();
    assert!(test_runner::load_times(&times_path).is_empty());
}

/// WP-206 Deliverable 1: `CARGO_TARGET_<TRIPLE>_RUNNER` is parsed and wraps
/// each test binary invocation.
#[test]
fn wp206_runner_wrapper_wraps_test_binaries() {
    assert_eq!(
        test_runner::runner_env_var("aarch64-unknown-linux-gnu"),
        "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER"
    );
    assert_eq!(
        test_runner::parse_runner("  prlimit   --as=4294967296  "),
        Some(vec![OsString::from("prlimit"), OsString::from("--as=4294967296")])
    );
    assert_eq!(test_runner::parse_runner("   "), None);

    let f = Fixture::new("runner-wrap");
    let log = f.path("runner.log");
    let wrapper = script(
        &f,
        "bin/wrapper",
        &format!(
            "echo \"WRAP:$*\" >> \"{}\"\n\
             shift\n\
             exec \"$@\"\n",
            log.display()
        ),
    );
    let bin = script(&f, "bin/testbin", "echo 'inside testbin'\n");

    let runner = vec![wrapper.into_os_string(), OsString::from("--tag")];
    let mut out = Vec::new();
    let mut opts = RunOptions::new(1, Some(&runner));
    opts.scratch_base = Some(f.root());
    let summary = test_runner::run_binaries_with_options(
        vec![spec_for("testbin", bin.clone())],
        &Pool::none(),
        &opts,
        &mut out,
    );
    let text = String::from_utf8(out).unwrap();
    assert!(summary.ok, "{text}");
    assert!(text.contains("inside testbin"), "{text}");
    let logged = std::fs::read_to_string(&log).unwrap();
    assert_eq!(logged.trim(), format!("WRAP:--tag {}", bin.display()));
}

/// MF3 real-workspace sanity check: `cargo metadata` yields non-empty exact
/// `test: true` target sets for both `test` (default members) and `kiln`.
#[test]
fn wp206_real_workspace_metadata_expected_targets_both_steps() {
    let root = xtask::repo_root();
    let cargo = xtask::ci::cargo();
    let out = Command::new(&cargo)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(&root)
        .env_remove("MAKEFLAGS")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "cargo metadata failed ({}): {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let meta = test_runner::parse_metadata(&String::from_utf8(out.stdout).unwrap()).unwrap();
    let test_expected = test_runner::expected_test_targets(&meta, &[]).unwrap();
    let kiln_expected = test_runner::expected_test_targets(&meta, xtask::ci::KILN_CRATES).unwrap();
    assert!(
        test_expected.expected.len() >= 70,
        "expected >=70 test targets, got {}",
        test_expected.expected.len()
    );
    assert!(
        kiln_expected.expected.len() >= 70,
        "expected >=70 kiln targets, got {}",
        kiln_expected.expected.len()
    );
    assert!(
        test_expected.expected.is_disjoint(&kiln_expected.expected),
        "test and kiln target sets must be disjoint"
    );
}

/// SF-A: stale `xtask-ci-out-<dead pid>-*` directories are swept at step start
/// while live-PID, own-PID, and unrelated entries are preserved.
#[test]
fn wp206_sfa_stale_scratch_sweep_removes_dead_keeps_live() {
    let f = Fixture::new("sfa-sweep");
    let scratch = f.path("scratch");
    std::fs::create_dir_all(&scratch).unwrap();

    // Spawn and reap a short child to obtain a guaranteed-dead PID.
    let mut dead_child = Command::new("true").spawn().unwrap();
    let dead_pid = dead_child.id();
    assert!(dead_child.wait().unwrap().success());

    // Keep a live child running for the duration of the sweep.
    let mut live_child = Command::new("sleep").arg("30").spawn().unwrap();
    let live_pid = live_child.id();
    // test-scratch: one case owner: the PID identifies the process or group this case checks.
    let my_pid = std::process::id();

    let stale = scratch.join(format!("xtask-ci-out-{dead_pid}-0"));
    let stale_file = stale.join("job-0.stdout");
    let own = scratch.join(format!("xtask-ci-out-{my_pid}-999"));
    let live = scratch.join(format!("xtask-ci-out-{live_pid}-0"));
    let other = scratch.join("unrelated-dir");
    let bad_pid = scratch.join("xtask-ci-out-notapid-0");
    for d in [&stale, &own, &live, &other, &bad_pid] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(&stale_file, b"leftover").unwrap();

    let removed = test_runner::sweep_stale_scratch_dirs(&scratch);
    assert_eq!(removed, 1, "exactly one stale dead-PID scratch dir should be removed");
    assert!(!stale.exists(), "stale dead-PID dir must be removed");
    assert!(own.is_dir(), "own-PID dir must be kept");
    assert!(live.is_dir(), "live-PID dir must be kept");
    assert!(other.is_dir(), "unrelated dir must be kept");
    assert!(bad_pid.is_dir(), "non-numeric pid dir must be kept");

    // Step start (`run_binaries_with_options`) also sweeps stale dirs automatically.
    std::fs::create_dir_all(&stale).unwrap();
    let ok = script(&f, "bin/ok", "echo ok\n");
    let mut out = Vec::new();
    let mut opts = RunOptions::new(1, None);
    opts.scratch_base = Some(&scratch);
    let summary = test_runner::run_binaries_with_options(
        vec![spec_for("ok", ok)],
        &Pool::none(),
        &opts,
        &mut out,
    );
    assert!(summary.ok);
    assert!(!stale.exists(), "stale dir must be swept at step start");
    assert!(live.is_dir(), "live-PID dir must remain after step start");

    let _ = live_child.kill();
    let _ = live_child.wait();
}

/// SF-B: `required-features` skips targets whose features are not enabled for
/// the step's feature set, includes targets enabled via default (including
/// transitive) features, and formats a clear note naming skipped targets.
#[test]
fn wp206_sfb_required_features_skips_disabled_and_names_them() {
    let json = r#"{
        "target_directory": "/build/target",
        "workspace_default_members": ["path+file:///ws/pkg#0.0.0"],
        "packages": [{
            "id": "path+file:///ws/pkg#0.0.0",
            "name": "pkg",
            "version": "0.1.0",
            "manifest_path": "/ws/pkg/Cargo.toml",
            "authors": [],
            "features": {
                "default": ["feat_a"],
                "feat_a": ["feat_b"],
                "feat_b": [],
                "extra": []
            },
            "targets": [
                {"name": "always", "kind": ["test"], "src_path": "/ws/pkg/tests/always.rs", "test": true},
                {"name": "needs_a", "kind": ["test"], "src_path": "/ws/pkg/tests/needs_a.rs", "test": true, "required-features": ["feat_a"]},
                {"name": "needs_b", "kind": ["test"], "src_path": "/ws/pkg/tests/needs_b.rs", "test": true, "required-features": ["feat_b"]},
                {"name": "needs_extra", "kind": ["test"], "src_path": "/ws/pkg/tests/needs_extra.rs", "test": true, "required-features": ["extra"]},
                {"name": "needs_both", "kind": ["test"], "src_path": "/ws/pkg/tests/needs_both.rs", "test": true, "required-features": ["feat_a", "extra"]}
            ]
        }]
    }"#;
    let meta = test_runner::parse_metadata(json).unwrap();
    let res = test_runner::expected_test_targets(&meta, &[]).unwrap();
    let names: Vec<&str> = res.expected.iter().map(|k| k.name.as_str()).collect();
    assert_eq!(names, ["always", "needs_a", "needs_b"]);
    assert_eq!(
        res.skipped_by_features,
        vec![
            SkippedTarget {
                package: "pkg".to_owned(),
                target: "needs_extra".to_owned(),
                missing_features: vec!["extra".to_owned()],
            },
            SkippedTarget {
                package: "pkg".to_owned(),
                target: "needs_both".to_owned(),
                missing_features: vec!["extra".to_owned()],
            },
        ]
    );
    let note = test_runner::format_skipped_features_note("test", &res.skipped_by_features).unwrap();
    assert!(note.contains("skipped 2 test targets"), "{note}");
    assert!(note.contains("pkg::needs_extra (requires extra)"), "{note}");
    assert!(note.contains("pkg::needs_both (requires extra)"), "{note}");

    // Enabling `extra` explicitly includes all 5 targets and yields no note.
    let all =
        test_runner::expected_test_targets_with_features(&meta, &[], &["extra"], false).unwrap();
    assert_eq!(all.expected.len(), 5);
    assert!(all.skipped_by_features.is_empty());
    assert_eq!(test_runner::format_skipped_features_note("test", &all.skipped_by_features), None);

    // Malformed `required-features` fails closed.
    let bad = r#"{"packages":[{"id":"p","name":"p","version":"0.0.0","manifest_path":"/p/Cargo.toml","targets":[{"name":"t","kind":["test"],"src_path":"/p/t.rs","test":true,"required-features":"extra"}]}]}"#;
    assert!(test_runner::parse_metadata(bad).is_err());
}

/// SF-E: direct unit tests of `verify_results_match_expected` for all 4 error
/// classes (missing, duplicate, extra, 0) plus happy path and missing metadata.
#[test]
fn wp206_sfe_verify_results_match_expected_all_four_cases() {
    let key = |name: &str| TargetKey {
        package_id: "path+file:///pkg#0.0.0".to_owned(),
        name: name.to_owned(),
        kind: vec!["test".to_owned()],
        src_path: PathBuf::from(format!("/pkg/tests/{name}.rs")),
    };
    let res_for = |name: &str, tk: Option<TargetKey>| BinaryResult {
        name: name.to_owned(),
        timing_key: format!("pkg::test::{name}"),
        display_path: format!("tests/{name}.rs"),
        target_key: tk,
        duration: Duration::from_millis(10),
        failure: None,
    };
    let make_summary = |results: Vec<BinaryResult>| RunSummary {
        ok: true,
        binaries_run: results.len(),
        longest: None,
        results,
        failures: Vec::new(),
        skips: Vec::new(),
    };

    let k_a = key("alpha");
    let k_b = key("beta");
    let k_c = key("gamma");
    let exp_ab: std::collections::BTreeSet<TargetKey> = [k_a.clone(), k_b.clone()].into();
    let exp_a: std::collections::BTreeSet<TargetKey> = [k_a.clone()].into();

    // Happy path.
    let ok_sum =
        make_summary(vec![res_for("alpha", Some(k_a.clone())), res_for("beta", Some(k_b.clone()))]);
    assert!(test_runner::verify_results_match_expected(&ok_sum, &exp_ab).is_ok());

    // 1. Missing: expected {alpha, beta}, ran only [alpha].
    let missing_sum = make_summary(vec![res_for("alpha", Some(k_a.clone()))]);
    let err = test_runner::verify_results_match_expected(&missing_sum, &exp_ab).unwrap_err();
    assert!(err.contains("ran 1 test binaries") && err.contains("expected 2"), "{err}");

    // 2. Duplicate: expected {alpha, beta}, ran [alpha, alpha] (same length 2!).
    let dup_sum = make_summary(vec![
        res_for("alpha", Some(k_a.clone())),
        res_for("alpha", Some(k_a.clone())),
    ]);
    let err = test_runner::verify_results_match_expected(&dup_sum, &exp_ab).unwrap_err();
    assert!(err.contains("ran more than once"), "{err}");

    // 3. Extra (both extra count and same-count mismatch).
    let extra_sum = make_summary(vec![
        res_for("alpha", Some(k_a.clone())),
        res_for("gamma", Some(k_c.clone())),
    ]);
    let err = test_runner::verify_results_match_expected(&extra_sum, &exp_a).unwrap_err();
    assert!(err.contains("ran 2 test binaries") && err.contains("expected 1"), "{err}");

    let wrong_sum = make_summary(vec![res_for("gamma", Some(k_c))]);
    let err = test_runner::verify_results_match_expected(&wrong_sum, &exp_a).unwrap_err();
    assert!(err.contains("did not match expected set") && err.contains("alpha"), "{err}");

    // 4. Zero: expected {alpha}, ran [].
    let zero_sum = make_summary(Vec::new());
    let err = test_runner::verify_results_match_expected(&zero_sum, &exp_a).unwrap_err();
    assert!(err.contains("ran 0 test binaries"), "{err}");

    // Missing target_key metadata.
    let no_key_sum = make_summary(vec![res_for("alpha", None)]);
    let err = test_runner::verify_results_match_expected(&no_key_sum, &exp_a).unwrap_err();
    assert!(err.contains("missing target metadata"), "{err}");
}

/// SF-E (kills O1): scratch base directory is completely empty after both a
/// passing run and a failing run (and a spawn-error run).
#[test]
fn wp206_sfe_scratch_empty_after_pass_and_fail() {
    let f = Fixture::new("sfe-scratch-empty");
    let pass_bin = script(&f, "bin/pass", "echo ok\n");
    let fail_bin = script(&f, "bin/fail", "echo boom >&2\nexit 1\n");

    for (label, specs) in [
        ("pass", vec![spec_for("pass", pass_bin)]),
        ("fail", vec![spec_for("fail", fail_bin)]),
        ("spawn-err", vec![spec_for("missing", f.path("bin/no-such-bin"))]),
    ] {
        let scratch = f.path(&format!("scratch-{label}"));
        std::fs::create_dir_all(&scratch).unwrap();
        let mut out = Vec::new();
        let mut opts = RunOptions::new(1, None);
        opts.scratch_base = Some(&scratch);
        let summary = test_runner::run_binaries_with_options(specs, &Pool::none(), &opts, &mut out);
        assert_eq!(summary.ok, label == "pass", "{label}");
        let leftovers: Vec<_> = std::fs::read_dir(&scratch).unwrap().flatten().collect();
        assert!(leftovers.is_empty(), "{label}: leftover scratch entries: {leftovers:?}");
    }
}

/// MF-A: `target_triple` consults only its explicit env callback and never
/// leaks ambient process `PATH` or `CARGO_BUILD_TARGET`.
#[test]
fn wp206_mfa_target_triple_does_not_leak_ambient_env() {
    // Empty env cannot find bare `rustc` via ambient PATH.
    assert_eq!(test_runner::target_triple(&|_| None), None);
    // Explicit `CARGO_BUILD_TARGET` is honoured without invoking rustc.
    assert_eq!(
        test_runner::target_triple(&|k| {
            (k == "CARGO_BUILD_TARGET").then(|| OsString::from("wasm32-unknown-unknown"))
        }),
        Some("wasm32-unknown-unknown".to_owned())
    );
}

// ---------------------------------------------------------------------------
// WP-229 FR1 (MF-3): production-path F1 race tests (`R2` mkdir-vs-registration
// and `R3` capture-file-vs-cleanup) through `run_binaries_with_options` + real
// signals using a tiny `LD_PRELOAD` delay shim (zero Rust `unsafe`).

#[cfg(target_os = "linux")]
const F1_SHIM_MODE_ENV: &str = "SLIP_WP229_F1_MODE";
#[cfg(target_os = "linux")]
const F1_SHIM_DIR_ENV: &str = "SLIP_WP229_F1_DIR";

#[cfg(target_os = "linux")]
const F1_SHIM_C: &str = r#"
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdarg.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <sys/stat.h>

static void hold_ms(long ms) {
    struct timespec now, end;
    clock_gettime(CLOCK_MONOTONIC, &end);
    end.tv_sec += ms / 1000;
    end.tv_nsec += (ms % 1000) * 1000000L;
    if (end.tv_nsec >= 1000000000L) { end.tv_sec += 1; end.tv_nsec -= 1000000000L; }
    for (;;) {
        clock_gettime(CLOCK_MONOTONIC, &now);
        if (now.tv_sec > end.tv_sec || (now.tv_sec == end.tv_sec && now.tv_nsec >= end.tv_nsec)) return;
        struct timespec d = { 0, 5000000L };
        nanosleep(&d, 0);
    }
}

static int mode_is(const char *m) {
    const char *v = getenv("SLIP_WP229_F1_SHIM");
    return v && strcmp(v, m) == 0;
}

static int is_capture(const char *p, const char *ext) {
    if (!p || !strstr(p, "xtask-ci-out-")) return 0;
    size_t n = strlen(p), e = strlen(ext);
    return n >= e && strcmp(p + n - e, ext) == 0;
}

typedef int (*open_fn)(const char *, int, ...);

static int do_open(const char *sym, const char *p, int flags, mode_t mode) {
    open_fn real = (open_fn)dlsym(RTLD_NEXT, sym);
    int fd = real(p, flags, mode);
    if (mode_is("capture") && (flags & O_CREAT) && is_capture(p, "/job-0.stdout")) hold_ms(1200);
    return fd;
}

int open64(const char *p, int flags, ...) {
    mode_t mode = 0;
    if (flags & O_CREAT) { va_list ap; va_start(ap, flags); mode = va_arg(ap, int); va_end(ap); }
    return do_open("open64", p, flags, mode);
}

int open(const char *p, int flags, ...) {
    mode_t mode = 0;
    if (flags & O_CREAT) { va_list ap; va_start(ap, flags); mode = va_arg(ap, int); va_end(ap); }
    return do_open("open", p, flags, mode);
}

int unlinkat(int fd, const char *p, int flags) {
    int (*real)(int, const char *, int) = dlsym(RTLD_NEXT, "unlinkat");
    if (mode_is("capture") && (flags & AT_REMOVEDIR) && p && strstr(p, "xtask-ci-out-")) hold_ms(2500);
    return real(fd, p, flags);
}

int unlink(const char *p) {
    int (*real)(const char *) = dlsym(RTLD_NEXT, "unlink");
    if (mode_is("capture") && p && strstr(p, "xtask-ci-out-") && strstr(p, "/job-")) hold_ms(8000);
    return real(p);
}

int mkdir(const char *p, mode_t mode) {
    int (*real)(const char *, mode_t) = dlsym(RTLD_NEXT, "mkdir");
    int r = real(p, mode);
    if (mode_is("mkdir") && p && strstr(p, "xtask-ci-out-")) hold_ms(1500);
    return r;
}
"#;

/// Re-executed helper for MF-3 F1 race tests (`wp229_f1_*`). No-op unless
/// `SLIP_WP229_F1_MODE` and `SLIP_WP229_F1_DIR` are set.
#[cfg(target_os = "linux")]
#[test]
fn wp229_f1_probe_entry() {
    let (Ok(_mode), Some(dir)) =
        (std::env::var(F1_SHIM_MODE_ENV), std::env::var_os(F1_SHIM_DIR_ENV))
    else {
        return;
    };
    let dir = PathBuf::from(dir);
    let spec = BinarySpec {
        name: "job".to_owned(),
        timing_key: "pkg::test::job".to_owned(),
        display_path: "tests/job.rs".to_owned(),
        target_key: None,
        executable: PathBuf::from("/bin/true"),
        args: Vec::new(),
        cwd: None,
        env: Vec::new(),
        expected_tests: None,
    };
    let mut out = Vec::new();
    let mut opts = RunOptions::new(1, None);
    opts.scratch_base = Some(&dir);
    let _ = test_runner::run_binaries_with_options(vec![spec], &Pool::none(), &opts, &mut out);
}

#[cfg(target_os = "linux")]
fn f1_find_entry(dir: &Path, pred: &dyn Fn(&Path) -> bool) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    rd.flatten().any(|e| {
        let p = e.path();
        pred(&p) || (p.is_dir() && f1_find_entry(&p, pred))
    })
}

#[cfg(target_os = "linux")]
fn f1_list_entries(dir: &Path) -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            v.push(p.display().to_string());
            if p.is_dir() {
                v.extend(f1_list_entries(&p));
            }
        }
    }
    v
}

#[cfg(target_os = "linux")]
fn run_f1_race_case(tag: &str, mode: &str, sig: i32, trigger: &dyn Fn(&Path) -> bool) {
    let f = Fixture::new(tag);
    f.write("f1_shim.c", F1_SHIM_C);
    let so = f.path("f1_shim.so");
    let st = Command::new("cc")
        .args(["-shared", "-fPIC", "-O1", "-o"])
        .arg(&so)
        .arg(f.path("f1_shim.c"))
        .arg("-ldl")
        .status()
        .expect("compile F1 LD_PRELOAD shim with cc");
    assert!(st.success(), "{tag}: cc failed to build F1 shim");

    let scratch = f.path("scratch");
    std::fs::create_dir_all(&scratch).unwrap();
    let exe = std::env::current_exe().unwrap();
    let mut child = Command::new(&exe)
        .args(["--exact", "wp229_f1_probe_entry", "--nocapture"])
        .current_dir(f.root())
        .env(F1_SHIM_MODE_ENV, mode)
        .env(F1_SHIM_DIR_ENV, &scratch)
        .env("SLIP_WP229_F1_SHIM", mode)
        .env("LD_PRELOAD", &so)
        .env_remove("MAKEFLAGS")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let deadline = Instant::now() + Duration::from_mins(1);
    while !f1_find_entry(&scratch, trigger) {
        if let Some(st) = child.try_wait().unwrap() {
            panic!("{tag}: probe exited prematurely ({st}) before trigger");
        }
        assert!(Instant::now() < deadline, "{tag}: trigger never seen");
        std::thread::sleep(Duration::from_millis(2));
    }

    let ok =
        Command::new("kill").args([format!("-{sig}"), child.id().to_string()]).status().unwrap();
    assert!(ok.success(), "{tag}: kill -{sig} failed");
    let st = wait_child_bounded(
        &mut child,
        Duration::from_mins(1),
        &format!("{tag}: F1 probe hung after signal {sig} (60s backstop)"),
    );
    assert_eq!(st.signal(), Some(sig), "{tag}: expected signal {sig}, got {st:?}");
    let left = f1_list_entries(&scratch);
    assert!(left.is_empty(), "{tag}: scratch left behind after signal {sig}: {left:?}");
}

/// WP-229 FR1 (MF-3, kills R3): `SIGTERM` arriving while `execute_one` is
/// creating capture files (`job-0.stdout` -> `job-0.stderr`) must not race
/// `remove_dir_all` or leave `xtask-ci-out-*` behind.
#[cfg(target_os = "linux")]
#[test]
fn wp229_f1_sigterm_capture_vs_cleanup_leaves_no_scratch() {
    run_f1_race_case("f1-capture-sigterm", "capture", 15, &|p| {
        p.file_name().is_some_and(|n| n == "job-0.stdout")
    });
}

/// WP-229 FR1 (MF-3, kills R2): `SIGTERM` arriving immediately after
/// `mkdir("xtask-ci-out-*")` returns must wait for registration under
/// `ScratchRegistry`'s lock and remove the directory cleanly.
#[cfg(target_os = "linux")]
#[test]
fn wp229_f1_sigterm_mkdir_vs_registration_leaves_no_scratch() {
    run_f1_race_case("f1-mkdir-sigterm", "mkdir", 15, &|p| {
        p.is_dir()
            && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("xtask-ci-out-"))
    });
}

/// WP-229 FR1 (MF-3 variant): same `mkdir`-vs-registration window under `SIGINT`.
#[cfg(target_os = "linux")]
#[test]
fn wp229_f1_sigint_mkdir_vs_registration_leaves_no_scratch() {
    run_f1_race_case("f1-mkdir-sigint", "mkdir", 2, &|p| {
        p.is_dir()
            && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("xtask-ci-out-"))
    });
}

/// WP-256 fix round 1, review 256 SF, its variant for the `test` step
/// (`spec/landed/harness/WP-256.md`, "The build of `slip`" item 3): a second
/// `bin` artifact of one package and name is refused by the parser, so the
/// `test` step's `CARGO_BIN_EXE_<name>` is never the last of two. Other
/// packages' bins of the same name and `example` artifacts stay apart.
#[test]
fn wp256_parser_refuses_a_second_bin_artifact_of_one_package() {
    let art = |pkg: &str, kind: &str, exe: &str| {
        format!(
            r#"{{"reason":"compiler-artifact","package_id":"path+file:///w/{pkg}#0.1.0","manifest_path":"/w/{pkg}/Cargo.toml","target":{{"kind":["{kind}"],"name":"tool","src_path":"/w/src/main.rs"}},"profile":{{"test":false}},"executable":"{exe}","fresh":false}}"#
        )
    };
    let a = art("p", "bin", "/t/a/debug/tool");
    let b = art("p", "bin", "/t/b/debug/tool");
    let e = test_runner::parse_cargo_messages(&format!("{a}\n{b}\n")).unwrap_err();
    assert_eq!(
        e,
        "cargo JSON stream line 2: a second `bin` artifact `tool` of package `path+file:///w/p#0.1.0`"
    );
    assert!(test_runner::parse_cargo_messages(&format!("{a}\n{a}\n")).is_err());

    let other = art("q", "bin", "/t/q/debug/tool");
    let example = art("p", "example", "/t/a/debug/examples/tool");
    let parsed = test_runner::parse_cargo_messages(&format!("{a}\n{other}\n{example}\n")).unwrap();
    assert_eq!(parsed.bin_exes.len(), 2);
    assert_eq!(
        parsed.bin_exes.get(&("path+file:///w/p#0.1.0".to_owned(), "tool".to_owned())),
        Some(&PathBuf::from("/t/a/debug/tool"))
    );
}

/// WP-256 fix round 2, review 256r1 finding 1 (`spec/harness.md` §2
/// residue (7)). Bug class: uniqueness counted over a de-duplicated map.
/// Cargo runs one package's build script twice when that package is also a
/// build dependency with other features (resolver 2), or for host and target
/// under an explicit build target, and its messages do not say which run a
/// test belongs to; their order varies run to run. The parser keeps every
/// run, in message order, and the step (`build_specs`) refuses a tested
/// package with two distinct runs, with the same error in either order. Was
/// the residue pin `wp256_residue_two_build_script_runs_of_one_package_collapse`.
#[test]
fn wp256_two_build_script_runs_of_a_tested_package_are_refused() {
    let id = "path+file:///w/p#0.1.0";
    let run = |hash: &str, feat: &str| {
        format!(
            r#"{{"reason":"build-script-executed","package_id":"{id}","linked_libs":[],"linked_paths":[],"cfgs":[],"env":[["PFEAT","{feat}"]],"out_dir":"/t/debug/build/p-{hash}/out"}}"#
        )
    };
    let test_art = format!(
        r#"{{"reason":"compiler-artifact","package_id":"{id}","manifest_path":"/w/p/Cargo.toml","target":{{"kind":["lib"],"name":"p","src_path":"/w/p/src/lib.rs"}},"profile":{{"test":true}},"executable":"/t/debug/deps/p-dae6","fresh":false}}"#
    );
    let meta = WorkspaceMeta::default();
    let (a, b) = (run("aaaa", "false"), run("bbbb", "true"));
    let want = format!(
        "package `{id}` ran its build script 2 times; cargo's messages do not say which run its tests belong to"
    );
    for stream in [format!("{a}\n{b}\n{test_art}\n"), format!("{b}\n{test_art}\n{a}\n")] {
        let parsed = test_runner::parse_cargo_messages(&stream).unwrap();
        assert_eq!(parsed.build_runs.get(id).map(Vec::len), Some(2), "every run is kept");
        let got = test_runner::build_specs(&parsed, &meta, OsStr::new("cargo"), Path::new("/w"));
        assert_eq!(got.map(|s| s.len()), Err(want.clone()), "{stream}");
    }
    // The same run reported twice is one run: its OUT_DIR and variables.
    let parsed = test_runner::parse_cargo_messages(&format!("{a}\n{a}\n{test_art}\n")).unwrap();
    let specs =
        test_runner::build_specs(&parsed, &meta, OsStr::new("cargo"), Path::new("/w")).unwrap();
    let env: BTreeMap<OsString, OsString> = specs[0].env.iter().cloned().collect();
    assert_eq!(env.get(OsStr::new("OUT_DIR")), Some(&OsString::from("/t/debug/build/p-aaaa/out")));
    assert_eq!(env.get(OsStr::new("PFEAT")), Some(&OsString::from("false")));
    // A dependency (no test of its own) whose build script ran twice: not
    // refused, and the tested package sees none of its runs.
    let dep = |hash: &str| {
        format!(
            r#"{{"reason":"build-script-executed","package_id":"path+file:///w/d#0.1.0","linked_libs":[],"linked_paths":[],"cfgs":[],"env":[["DFEAT","{hash}"]],"out_dir":"/t/debug/build/d-{hash}/out"}}"#
        )
    };
    let parsed = test_runner::parse_cargo_messages(&format!(
        "{}\n{}\n{test_art}\n",
        dep("cccc"),
        dep("dddd")
    ))
    .unwrap();
    let specs =
        test_runner::build_specs(&parsed, &meta, OsStr::new("cargo"), Path::new("/w")).unwrap();
    let env: BTreeMap<OsString, OsString> = specs[0].env.iter().cloned().collect();
    assert!(!env.contains_key(OsStr::new("OUT_DIR")), "{env:?}");
    assert!(!env.contains_key(OsStr::new("DFEAT")), "{env:?}");
}

/// WP-256 fix round 2, review 256r1's order-dependence probe
/// (`zz_review_256r1_two_build_script_runs_are_order_dependent`), landed:
/// the parser's result for one package's two build-script runs is the same
/// set of runs in either message order, and the run a test would see is the
/// same answer (a refusal) in either order.
#[test]
fn wp256_two_build_script_runs_do_not_depend_on_message_order() {
    let run = |hash: &str, feat: &str| {
        format!(
            r#"{{"reason":"build-script-executed","package_id":"path+file:///w/p#0.1.0","linked_libs":[],"linked_paths":[],"cfgs":[],"env":[["PFEAT","{feat}"]],"out_dir":"/t/debug/build/p-{hash}/out"}}"#
        )
    };
    let test_art = r#"{"reason":"compiler-artifact","package_id":"path+file:///w/p#0.1.0","manifest_path":"/w/p/Cargo.toml","target":{"kind":["lib"],"name":"p","src_path":"/w/p/src/lib.rs"},"profile":{"test":true},"executable":"/t/debug/deps/p-dae6","fresh":false}"#;
    let (a, b) = (run("aaaa", "false"), run("bbbb", "true"));
    let one = test_runner::parse_cargo_messages(&format!("{a}\n{b}\n{test_art}\n")).unwrap();
    let two = test_runner::parse_cargo_messages(&format!("{b}\n{a}\n{test_art}\n")).unwrap();
    let as_set = |p: &test_runner::ParsedBuild| {
        let mut runs = p.build_runs.get("path+file:///w/p#0.1.0").cloned().unwrap_or_default();
        runs.sort_by(|x, y| x.out_dir.cmp(&y.out_dir));
        runs
    };
    assert_eq!(as_set(&one), as_set(&two));
    assert_eq!(as_set(&one).len(), 2);
    let seen = |p: &test_runner::ParsedBuild| {
        test_runner::tested_build_run(p, "path+file:///w/p#0.1.0")
            .map(Option::<&test_runner::BuildScriptRun>::cloned)
    };
    assert_eq!(seen(&one), seen(&two));
    assert!(seen(&one).is_err());
}

/// Puts the real jobserver helper into the scheduler's end state (review
/// 263r3 N-1): it is blocked reading the empty FIFO for a request the
/// implicit token already served, and the only pool byte is then returned,
/// which wakes that abandoned read. Returns once the byte is written back.
fn stale_read_then_return(pool: &Pool) {
    let implicit = pool.try_acquire().expect("implicit");
    assert_eq!(implicit.kind(), Kind::Implicit);
    let pooled = pool.acquire();
    assert!(matches!(pooled.kind(), Kind::Pool(_)));
    let (tx, rx) = std::sync::mpsc::channel();
    let req = pool.request(move |t| {
        let _ = tx.send(t);
    });
    let dl = Instant::now() + Duration::from_mins(1);
    while !pool.helper_is_reading() {
        assert!(Instant::now() < dl, "helper never read");
        std::hint::spin_loop();
    }
    drop(implicit);
    let served = rx.recv_timeout(Duration::from_mins(1)).expect("served by the implicit token");
    assert_eq!(served.kind(), Kind::Implicit);
    drop(req);
    drop(served);
    assert_eq!(pool.pending_count(), 0);
    assert!(pool.helper_is_reading());
    drop(pooled);
}

/// Review 263r3 N-1: the real abandoned-read window (a raw FIFO count right
/// after the last byte returns sees 0 in ~10% of rounds unpinned), measured
/// through the return barrier: never short, and the helper is left idle.
#[test]
fn wp263_barrier_settles_the_real_abandoned_helper_read() {
    let f = Fixture::empty("wp263-barrier-real-read");
    let (fifo, _hold) = mkfifo(&f, "js1.fifo", 1);
    let pool = Pool::from_fifo(&fifo).unwrap();
    for _ in 0..400 {
        stale_read_then_return(&pool);
        assert_fifo_tokens_returned(&pool, &fifo, 1);
        assert!(!pool.helper_is_reading(), "the barrier left the helper reading");
    }
}
