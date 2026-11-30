//! Unit and integration tests for `xtask::test_runner` (`docs/wp/WP-206.md`).

#![cfg(unix)]

mod common;

use common::Fixture;
use slip_exec::jobserver::{self, Pool};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs::OpenOptions;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use xtask::test_runner::{
    self, BinaryResult, BinarySpec, ConcurrencyLimit, ExpectedTests, FailureReason, PackageMeta,
    RunOptions, RunSummary, ShardConfig, ShardSpec, SkippedTarget, TargetKey, TargetMeta,
    WorkspaceMeta,
};

fn script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    // `common::wait_executable` invokes the script with `--probe` to avoid
    // `ETXTBSY` races; every test script handles `--probe` first.
    let full = format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}");
    f.write(rel, &full);
    let path = f.path(rel);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&path);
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
        env_remove: Vec::new(),
        expected_tests: ExpectedTests::Uncounted,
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
                    doctest: true,
                    required_features: Vec::new(),
                },
                TargetMeta {
                    name: "slip_kiln".to_owned(),
                    kind: vec!["lib".to_owned()],
                    src_path: PathBuf::from("/workspace/slip/crates/slip_kiln/src/lib.rs"),
                    test: true,
                    doctest: true,
                    required_features: Vec::new(),
                },
                TargetMeta {
                    name: "ranges".to_owned(),
                    kind: vec!["test".to_owned()],
                    src_path: PathBuf::from("/workspace/slip/crates/slip_kiln/tests/ranges.rs"),
                    test: true,
                    doctest: true,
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
                    doctest: true,
                    required_features: Vec::new(),
                },
                TargetMeta {
                    name: "cli".to_owned(),
                    kind: vec!["test".to_owned()],
                    src_path: PathBuf::from("/workspace/slip/crates/slip_cli/tests/cli.rs"),
                    test: true,
                    doctest: true,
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
        parsed.out_dirs.get("path+file:///workspace/slip/crates/slip_kiln#0.0.0"),
        Some(&PathBuf::from("/build/target/debug/build/slip_kiln-2222/out"))
    );
    assert_eq!(
        parsed.build_env.get("path+file:///workspace/slip/crates/slip_kiln#0.0.0"),
        Some(&vec![("SLIP_KILN_PIN".to_owned(), "040bc36bf".to_owned())])
    );

    let (meta, _) = fixture_workspace_meta();

    let specs = test_runner::build_specs(
        &parsed,
        &meta,
        OsStr::new("/usr/bin/cargo"),
        Path::new("/workspace/slip"),
        &["SLIP_DIGEST_ONLY"],
    );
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
        &[],
    );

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

/// MF1 critical regression test (Probe P7): 16-token FIFO with `max_parallel=4`
/// MUST NEVER exceed 4 concurrent binaries (previously ran 17!), and a 0-token
/// FIFO completes sequentially using the implicit token.
#[test]
fn wp206_mf1_fifo_16_and_0_tokens_respect_n() {
    let f = Fixture::new("mf1-16tok");
    let active = f.path("active");
    let peaks = f.path("peaks");
    std::fs::create_dir_all(&active).unwrap();
    std::fs::create_dir_all(&peaks).unwrap();
    let probe = script(
        &f,
        "bin/probe",
        &format!(
            "id=\"$1\"\n: > \"{a}/$id\"\nsleep 0.15\nn=$(ls -1 \"{a}\" | wc -l | tr -d ' ')\necho \"$n\" > \"{p}/$id\"\nsleep 0.1\nrm -f \"{a}/$id\"\n",
            a = active.display(),
            p = peaks.display()
        ),
    );
    let (fifo, _hold) = mkfifo(&f, "js16.fifo", 16);
    let (pool, cap) =
        test_runner::resolve_pool(Some(&format!("--jobserver-auth=fifo:{}", fifo.display())), 4);
    assert_eq!(cap, 4);
    let specs: Vec<BinarySpec> = (0..12)
        .map(|i| {
            let mut s = spec_for(&format!("p{i}"), probe.clone());
            s.args = vec![OsString::from(format!("p{i}"))];
            s
        })
        .collect();
    let mut out = Vec::new();
    let mut opts = RunOptions::new(cap, None);
    opts.scratch_base = Some(f.root());
    let summary = test_runner::run_binaries_with_options(specs, &pool, &opts, &mut out);
    assert!(summary.ok);
    assert_eq!(summary.binaries_run, 12);
    assert_eq!(jobserver::status(&fifo).unwrap(), 16, "all 16 tokens returned");
    let max_seen: usize = (0..12)
        .map(|i| {
            std::fs::read_to_string(peaks.join(format!("p{i}"))).unwrap().trim().parse().unwrap()
        })
        .max()
        .unwrap();
    assert!(
        max_seen <= 4,
        "16-token FIFO with N=4 must never exceed 4 concurrent binaries, saw {max_seen}"
    );
    assert!(max_seen >= 2, "expected parallel execution, saw {max_seen}");

    // 0-token FIFO still completes sequentially using implicit token.
    let (fifo0, _hold0) = mkfifo(&f, "js0.fifo", 0);
    let (pool0, cap0) =
        test_runner::resolve_pool(Some(&format!("--jobserver-auth=fifo:{}", fifo0.display())), 4);
    let specs0: Vec<BinarySpec> = (0..3)
        .map(|i| {
            let mut s = spec_for(&format!("z{i}"), probe.clone());
            s.args = vec![OsString::from(format!("z{i}"))];
            s
        })
        .collect();
    let mut out0 = Vec::new();
    let mut opts0 = RunOptions::new(cap0, None);
    opts0.scratch_base = Some(f.root());
    let s0 = test_runner::run_binaries_with_options(specs0, &pool0, &opts0, &mut out0);
    assert!(s0.ok);
    assert_eq!(s0.binaries_run, 3);
    assert_eq!(jobserver::status(&fifo0).unwrap(), 0);
}

/// WP-206 Tests item 2 (and Mutation 2 kill): the scheduler runs at most N
/// binaries concurrently, both with `Pool::none()` and with a FIFO jobserver,
/// and returns every jobserver token on completion.
#[test]
fn wp206_scheduler_respects_max_concurrency_and_jobserver_tokens() {
    let f = Fixture::new("concurrency");
    let active = f.path("active");
    let peaks = f.path("peaks");
    std::fs::create_dir_all(&active).unwrap();
    std::fs::create_dir_all(&peaks).unwrap();

    let probe = script(
        &f,
        "bin/probe",
        &format!(
            "set -eu\n\
             id=\"$1\"\n\
             mark=\"{active}/$id\"\n\
             : > \"$mark\"\n\
             n=$(ls -1 \"{active}\" | wc -l | tr -d ' ')\n\
             echo \"$n\" > \"{peaks}/$id\"\n\
             sleep 0.15\n\
             n2=$(ls -1 \"{active}\" | wc -l | tr -d ' ')\n\
             if [ \"$n2\" -gt \"$n\" ]; then echo \"$n2\" > \"{peaks}/$id\"; fi\n\
             rm -f \"$mark\"\n\
             echo \"ok $id\"\n",
            active = active.display(),
            peaks = peaks.display(),
        ),
    );

    // 1. Cap N = 2 without jobserver over 6 binaries.
    let specs: Vec<BinarySpec> = (0..6)
        .map(|i| {
            let mut s = spec_for(&format!("job{i}"), probe.clone());
            s.args = vec![OsString::from(format!("j{i}"))];
            s
        })
        .collect();

    let mut out = Vec::new();
    let mut opts = RunOptions::new(2, None);
    opts.scratch_base = Some(f.root());
    let summary = test_runner::run_binaries_with_options(specs, &Pool::none(), &opts, &mut out);
    assert!(summary.ok);
    assert_eq!(summary.binaries_run, 6);

    let max_seen: usize = (0..6)
        .map(|i| {
            std::fs::read_to_string(peaks.join(format!("j{i}")))
                .unwrap()
                .trim()
                .parse::<usize>()
                .unwrap()
        })
        .max()
        .unwrap();
    assert!(max_seen <= 2, "scheduler exceeded max_parallel=2: saw {max_seen} concurrent binaries");
    assert_eq!(max_seen, 2, "scheduler failed to run 2 binaries concurrently");

    // 2. FIFO jobserver with 1 pool token (+ 1 implicit = 2 concurrent), even
    //    when max_parallel is 8. Every token must be returned after completion
    //    including when one binary fails.
    let (fifo, _fifo_hold) = mkfifo(&f, "jobserver.fifo", 1);
    let pool = Pool::from_fifo(&fifo).unwrap();
    let fail_probe = script(
        &f,
        "bin/fail-probe",
        &format!(
            "set -eu\n\
             id=\"$1\"\n\
             mark=\"{active}/$id\"\n\
             : > \"$mark\"\n\
             sleep 0.15\n\
             n=$(ls -1 \"{active}\" | wc -l | tr -d ' ')\n\
             echo \"$n\" > \"{peaks}/$id\"\n\
             rm -f \"$mark\"\n\
             exit 7\n",
            active = active.display(),
            peaks = peaks.display(),
        ),
    );

    let mut fifo_specs: Vec<BinarySpec> = (0..4)
        .map(|i| {
            let mut s = spec_for(&format!("fjob{i}"), probe.clone());
            s.args = vec![OsString::from(format!("f{i}"))];
            s
        })
        .collect();
    let mut failing = spec_for("ffail", fail_probe);
    failing.args = vec![OsString::from("ffail")];
    fifo_specs.insert(1, failing);

    let mut out = Vec::new();
    let mut opts = RunOptions::new(8, None);
    opts.scratch_base = Some(f.root());
    let summary = test_runner::run_binaries_with_options(fifo_specs, &pool, &opts, &mut out);
    assert!(!summary.ok);
    assert_eq!(summary.binaries_run, 5);
    assert_eq!(jobserver::status(&fifo).unwrap(), 1, "all jobserver tokens must be returned");

    let fifo_max: usize = ["f0", "f1", "f2", "f3", "ffail"]
        .iter()
        .map(|id| std::fs::read_to_string(peaks.join(id)).unwrap().trim().parse::<usize>().unwrap())
        .max()
        .unwrap();
    assert!(
        fifo_max <= 2,
        "jobserver pool (1 implicit + 1 fifo) exceeded 2 concurrent: saw {fifo_max}"
    );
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
        let fast = dir.join("bin/fast");
        (0..20)
            .map(|i| {
                let mut s = spec_for(&format!("fast{i}"), fast.clone());
                s.args = vec![OsString::from(format!("fast{i}")), OsString::from(&marker)];
                s
            })
            .collect()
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

fn pid_alive_with_marker(pid: u32, marker: &str) -> bool {
    let proc_dir = PathBuf::from(format!("/proc/{pid}"));
    let state = std::fs::read_to_string(proc_dir.join("stat")).unwrap_or_default();
    let zombie = state.rsplit_once(')').is_some_and(|(_, rest)| rest.trim_start().starts_with('Z'));
    let cmdline = std::fs::read(proc_dir.join("cmdline")).unwrap_or_default();
    !zombie && String::from_utf8_lossy(&cmdline).contains(marker)
}

fn run_signal_case(tag: &str, sig: i32, use_fifo: bool, mode: &str) {
    let f = Fixture::new(tag);
    let pids_dir = f.path("pids");
    let scratch_dir = f.path("scratch");
    std::fs::create_dir_all(&pids_dir).unwrap();
    std::fs::create_dir_all(&scratch_dir).unwrap();
    let marker = format!("slip-runner-sig-{}", f.root().file_name().unwrap().to_string_lossy());

    if mode == "race-finish" {
        let _fast = script(
            &f,
            "bin/fast",
            &format!(
                "id=\"$1\"\n\
                 echo \"$$\" > \"{pids}/$id.pid\"\n\
                 sleep 0.15\n",
                pids = pids_dir.display()
            ),
        );
    } else {
        // Each binary records its own PID and spawns a background grandchild
        // (`sh -c 'sleep 30' <marker>`) whose PID is also recorded, proving
        // process-group kill reaches grandchildren too.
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
                 exec sh -c 'sleep 30' \"$marker\"\n",
                pids = pids_dir.display()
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
    let mut child = cmd.spawn().unwrap();

    // Wait until all 4 binaries (or at least 3 in race-finish) have started
    // and (when using FIFO) tokens have been taken from the FIFO.
    let deadline = Instant::now() + Duration::from_secs(15);
    let wanted = if mode == "race-finish" { 3 } else { 4 };
    loop {
        if let Some(st) = child.try_wait().unwrap() {
            panic!("{tag}: probe exited prematurely with {st}");
        }
        let pid_count = std::fs::read_dir(&pids_dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "pid"))
            .count();
        let fifo_taken = match &fifo_pair {
            Some((fifo, _)) => jobserver::status(fifo).unwrap() < 4,
            None => true,
        };
        if pid_count >= wanted && fifo_taken {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "{tag}: timed out waiting for binaries (count={pid_count})"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    // Send signal to the probe process.
    let kill_ok =
        Command::new("kill").args([format!("-{sig}"), child.id().to_string()]).status().unwrap();
    assert!(kill_ok.success());

    let status = child.wait().unwrap();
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
    let reap_deadline = Instant::now() + Duration::from_secs(5);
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
        &format!("sleep 0.1\necho 'slow passed'\n: > '{}/ok_slow'\n", markers.display()),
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
    let mut writer = std::fs::File::create(&busy).unwrap();
    writer.write_all(b"#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&busy, std::fs::Permissions::from_mode(0o755)).unwrap();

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

/// SF4: file-backed stdout/stderr does not stall on orphaned grandchildren
/// holding fds, handles large (>256 KiB) output without pipe deadlock, cleans
/// up scratch files, and prints periodic heartbeats.
#[test]
fn wp206_file_output_no_pipe_stall_large_output_and_heartbeat() {
    let f = Fixture::new("sf4-files");
    let scratch = f.path("scratch");
    std::fs::create_dir_all(&scratch).unwrap();

    // 1. Orphaned grandchild holding stdout/stderr must NOT delay completion.
    let orphan = script(&f, "bin/orphan", "sleep 6 &\necho parent-done\nexit 0\n");
    let start = Instant::now();
    let mut out = Vec::new();
    let mut opts = RunOptions::new(1, None);
    opts.scratch_base = Some(&scratch);
    let s = test_runner::run_binaries_with_options(
        vec![spec_for("orphan", orphan)],
        &Pool::none(),
        &opts,
        &mut out,
    );
    let elapsed = start.elapsed();
    let text = String::from_utf8(out).unwrap();
    assert!(s.ok, "{text}");
    assert!(text.contains("parent-done"), "{text}");
    assert!(
        elapsed < Duration::from_secs(3),
        "orphaned grandchild stalled runner for {:.2}s (expected < 3s)",
        elapsed.as_secs_f64()
    );

    // 2. Large (> 256 KiB each on stdout and stderr) output never deadlocks.
    let big = script(
        &f,
        "bin/big",
        "python3 -c 'import sys; sys.stdout.write(\"A\" * 262144 + \"\\nOUT_END\\n\"); sys.stderr.write(\"B\" * 262144 + \"\\nERR_END\\n\")'\n",
    );
    let mut out_big = Vec::new();
    let s_big = test_runner::run_binaries_with_options(
        vec![spec_for("big", big)],
        &Pool::none(),
        &opts,
        &mut out_big,
    );
    let text_big = String::from_utf8(out_big).unwrap();
    assert!(s_big.ok);
    assert!(text_big.contains("OUT_END") && text_big.contains("ERR_END"));
    assert!(text_big.len() > 500_000);

    // 3. Periodic heartbeat prints elapsed and active binary names.
    let slow = script(&f, "bin/slow", "sleep 0.4\necho slow-ok\n");
    let mut out_hb = Vec::new();
    let mut opts_hb = RunOptions::new(1, None);
    opts_hb.scratch_base = Some(&scratch);
    opts_hb.heartbeat = Duration::from_millis(120);
    let s_hb = test_runner::run_binaries_with_options(
        vec![spec_for("slow", slow)],
        &Pool::none(),
        &opts_hb,
        &mut out_hb,
    );
    let text_hb = String::from_utf8(out_hb).unwrap();
    assert!(s_hb.ok, "{text_hb}");
    assert!(
        text_hb.contains("still running (") && text_hb.contains("slow ("),
        "expected heartbeat line: {text_hb}"
    );

    // 4. Scratch directory cleaned up (zero leftover subdirs).
    let leftovers: Vec<_> = std::fs::read_dir(&scratch).unwrap().flatten().collect();
    assert!(leftovers.is_empty(), "leftover scratch dirs: {leftovers:?}");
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
    };

    let k_a = key("alpha");
    let k_b = key("beta");
    let k_c = key("gamma");
    let exp_ab: BTreeSet<TargetKey> = [k_a.clone(), k_b.clone()].into();
    let exp_a: BTreeSet<TargetKey> = [k_a.clone()].into();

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

fn named_spec(pkg: &str, name: &str) -> BinarySpec {
    let exe = PathBuf::from(format!("/fake/target/debug/deps/{pkg}-{name}"));
    BinarySpec {
        name: name.to_owned(),
        timing_key: format!("{pkg}::test::{name}"),
        display_path: format!("crates/{pkg}/tests/{name}.rs ({})", exe.display()),
        target_key: Some(TargetKey {
            package_id: format!("path+file:///fake/crates/{pkg}#0.0.0"),
            name: name.to_owned(),
            kind: vec!["test".to_owned()],
            src_path: PathBuf::from(format!("/fake/crates/{pkg}/tests/{name}.rs")),
        }),
        executable: exe,
        args: Vec::new(),
        cwd: None,
        env: Vec::new(),
        env_remove: Vec::new(),
        expected_tests: ExpectedTests::Uncounted,
    }
}

/// WP-213: `--shard <i>/<n>` parser accepts valid 1-based specs and rejects
/// every malformed/out-of-range variant.
#[test]
fn wp213_shard_spec_parse_valid_and_adversarial() {
    assert_eq!(ShardSpec::parse("1/1"), Ok(ShardSpec { index: 1, total: 1 }));
    assert_eq!(ShardSpec::parse("2/4"), Ok(ShardSpec { index: 2, total: 4 }));
    assert_eq!(ShardSpec::parse("8/8"), Ok(ShardSpec { index: 8, total: 8 }));
    assert_eq!(ShardSpec::parse("3/10"), Ok(ShardSpec { index: 3, total: 10 }));

    for bad in [
        "",
        "1",
        "1/2/3",
        "0/4",
        "5/4",
        "2/1",
        "1/0",
        "0/0",
        "/4",
        "1/",
        "-1/4",
        "+1/4",
        "1/+4",
        " 1/4",
        "1/4 ",
        "a/4",
        "1/b",
        "9999999999999999999999999999/1",
    ] {
        assert!(ShardSpec::parse(bad).is_err(), "expected invalid shard `{bad}`");
    }
}

fn assert_exact_shard_partition(
    mode_name: &str,
    specs: &[BinarySpec],
    test_names: &BTreeMap<String, Vec<String>>,
    expected_all: &BTreeSet<(String, String)>,
    cfg: &ShardConfig,
) {
    let prev_times = BTreeMap::new();
    for n in 1..=8 {
        let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
        for i in 1..=n {
            let shard = ShardSpec { index: i, total: n };
            let shard_specs =
                test_runner::materialize_shard_specs(specs, cfg, shard, &prev_times, &mut |spec| {
                    Ok(test_names[&spec.timing_key].clone())
                })
                .unwrap_or_else(|e| panic!("{mode_name} shard {shard}: {e}"));

            for run_spec in shard_specs {
                if run_spec.args.is_empty() {
                    for t in &test_names[&run_spec.timing_key] {
                        assert!(
                            seen.insert((run_spec.timing_key.clone(), t.clone())),
                            "{mode_name} n={n}: duplicate test ({}, {t}) on shard {i}",
                            run_spec.timing_key
                        );
                    }
                } else {
                    assert_eq!(run_spec.args[0], OsStr::new("--exact"));
                    assert!(run_spec.args.len() >= 2, "{mode_name} n={n}: empty --exact slice");
                    for raw_name in &run_spec.args[1..] {
                        let t = raw_name.to_str().unwrap().to_owned();
                        assert!(
                            seen.insert((run_spec.timing_key.clone(), t.clone())),
                            "{mode_name} n={n}: duplicate split test ({}, {t}) on shard {i}",
                            run_spec.timing_key
                        );
                    }
                }
            }
        }
        assert_eq!(seen, *expected_all, "{mode_name} n={n}: union mismatch");
    }
}

/// WP-213 Rules test 1: for a fixed binary list, fixed test names, and shard
/// table (with durations, splits, stale entries, unknown binaries, small-test
/// split binaries, and empty-test split binaries), the shards partition the
/// exact test set with zero drops and zero duplicates for `n = 1..=8`, in both
/// greedy-duration and round-robin modes.
#[test]
fn wp213_partition_exact_disjoint_union_for_n_1_through_8() {
    let specs = vec![
        named_spec("slip_kiln", "ranges"),
        named_spec("slip_script", "subject_calls"),
        named_spec("slip_kiln", "written_operators"),
        named_spec("slip_digest", "rules"),
        named_spec("slip_digest", "reach"),
        named_spec("slip_cli", "rename"),
        named_spec("slip_cli", "pitfalls"),
        named_spec("slip_model", "small_split"),
        named_spec("slip_model", "empty_split"),
        named_spec("slip_model", "unknown_new"),
    ];

    let mut test_names: BTreeMap<String, Vec<String>> = BTreeMap::new();
    test_names.insert(
        "slip_kiln::test::ranges".to_owned(),
        (0..11).map(|i| format!("ranges::case_{i:02}")).collect(),
    );
    test_names.insert(
        "slip_script::test::subject_calls".to_owned(),
        (0..7).map(|i| format!("calls::t_{i:02}")).collect(),
    );
    test_names.insert(
        "slip_model::test::small_split".to_owned(),
        vec!["only_a".to_owned(), "only_b".to_owned()],
    );
    test_names.insert("slip_model::test::empty_split".to_owned(), Vec::new());
    for spec in &specs {
        test_names
            .entry(spec.timing_key.clone())
            .or_insert_with(|| vec!["test_1".to_owned(), "test_2".to_owned()]);
    }

    let expected_all: BTreeSet<(String, String)> = specs
        .iter()
        .flat_map(|s| {
            test_names[&s.timing_key].iter().map(move |t| (s.timing_key.clone(), t.clone()))
        })
        .collect();

    let mut full_cfg = ShardConfig::default();
    full_cfg.splits.insert("slip_kiln::test::ranges".to_owned(), 4);
    full_cfg.splits.insert("slip_script::subject_calls".to_owned(), 2);
    full_cfg.splits.insert("slip_model::test::small_split".to_owned(), 4);
    full_cfg.splits.insert("slip_model::test::empty_split".to_owned(), 3);
    full_cfg.splits.insert("slip_removed::test::ghost".to_owned(), 5);
    full_cfg.durations.insert("slip_kiln::test::ranges".to_owned(), 313.0);
    full_cfg.durations.insert("slip_script::test::subject_calls".to_owned(), 121.0);
    full_cfg.durations.insert("slip_kiln::test::written_operators".to_owned(), 85.0);
    full_cfg.durations.insert("slip_digest::test::rules".to_owned(), 60.0);
    full_cfg.durations.insert("slip_digest::test::reach".to_owned(), 40.0);
    full_cfg.durations.insert("slip_cli::test::rename".to_owned(), 25.0);
    full_cfg.durations.insert("slip_cli::test::pitfalls".to_owned(), 15.0);
    full_cfg.durations.insert("slip_model::test::small_split".to_owned(), 4.0);
    full_cfg.durations.insert("slip_model::test::empty_split".to_owned(), 0.5);
    full_cfg.durations.insert("slip_removed::test::ghost".to_owned(), 999.0);

    let empty_cfg = ShardConfig::default();
    let split_only_cfg =
        ShardConfig { durations: BTreeMap::new(), splits: full_cfg.splits.clone() };

    for (mode_name, cfg) in [
        ("durations+splits", &full_cfg),
        ("round-robin-no-table", &empty_cfg),
        ("round-robin-with-splits", &split_only_cfg),
    ] {
        assert_exact_shard_partition(mode_name, &specs, &test_names, &expected_all, cfg);
    }

    // Unknown binary goes to the lightest shard under greedy balance.
    let small =
        vec![named_spec("p", "heavy"), named_spec("p", "light"), named_spec("p", "unknown_bin")];
    let mut cfg2 = ShardConfig::default();
    cfg2.durations.insert("p::test::heavy".to_owned(), 100.0);
    cfg2.durations.insert("p::test::light".to_owned(), 10.0);
    let buckets = test_runner::assign_shards(&small, &cfg2, 2);
    assert_eq!(buckets[0].len(), 1);
    assert_eq!(small[buckets[0][0].spec_index].name, "heavy");
    let shard2_names: Vec<&str> =
        buckets[1].iter().map(|a| small[a.spec_index].name.as_str()).collect();
    assert!(
        shard2_names.contains(&"light") && shard2_names.contains(&"unknown_bin"),
        "unknown binary must go to lightest shard: {shard2_names:?}"
    );
}

/// WP-213 Rules test 2: `--shard 1/1` preserves today's exact `order_longest_first`
/// order and does not split any binary even when `ci-shards.toml` has different
/// durations and `[splits]` entries.
#[test]
fn wp213_shard_1_of_1_preserves_todays_order() {
    let specs = vec![
        named_spec("slip_kiln", "ranges"),
        named_spec("slip_script", "subject_calls"),
        named_spec("slip_digest", "rules"),
        named_spec("slip_model", "alpha"),
    ];
    let mut prev_times = BTreeMap::new();
    prev_times.insert("slip_digest::test::rules".to_owned(), 90.0);
    prev_times.insert("slip_kiln::test::ranges".to_owned(), 30.0);
    prev_times.insert("slip_script::test::subject_calls".to_owned(), 10.0);

    let mut today = specs.clone();
    test_runner::order_longest_first(&mut today, &prev_times);

    // Opposite durations and split rules in ShardConfig must NOT alter `--shard 1/1`.
    let mut cfg = ShardConfig::default();
    cfg.splits.insert("slip_kiln::test::ranges".to_owned(), 4);
    cfg.splits.insert("slip_script::test::subject_calls".to_owned(), 2);
    cfg.durations.insert("slip_model::test::alpha".to_owned(), 999.0);

    let sharded = test_runner::materialize_shard_specs(
        &specs,
        &cfg,
        ShardSpec { index: 1, total: 1 },
        &prev_times,
        &mut |_| panic!("--shard 1/1 must never invoke --list"),
    )
    .unwrap();
    assert_eq!(sharded, today);
}

/// WP-213: `ShardConfig` TOML parser/writer roundtrips cleanly, preserves
/// `[splits]` on `save_durations`, ignores missing files, and fails closed on
/// malformed TOML.
#[test]
fn wp213_shard_config_toml_roundtrip_and_fail_closed() {
    let f = Fixture::new("shard-cfg");
    let missing = f.path("does-not-exist.toml");
    assert_eq!(ShardConfig::load(&missing).unwrap(), ShardConfig::default());

    let path = f.path("ci-shards.toml");
    f.write(
        "ci-shards.toml",
        "# comment\n\
         [splits]\n\
         \"slip_kiln::test::ranges\" = 4\n\
         \"slip_script::test::subject_calls\" = 2\n\n\
         [durations]\n\
         \"slip_kiln::test::ranges\" = 313.0 # inline comment\n\
         \"slip_model::test::keep_me\" = 1.5\n",
    );
    let mut updates = BTreeMap::new();
    updates.insert("slip_kiln::test::ranges".to_owned(), 200.256);
    updates.insert("slip_digest::test::rules".to_owned(), 12.5);
    ShardConfig::save_durations(&path, &updates).unwrap();

    let reloaded = ShardConfig::load(&path).unwrap();
    assert_eq!(reloaded.split_parts("slip_kiln::test::ranges"), 4);
    assert_eq!(reloaded.split_parts("slip_script::test::subject_calls"), 2);
    assert_eq!(reloaded.duration_for("slip_kiln::test::ranges"), Some(200.26));
    assert_eq!(reloaded.duration_for("slip_model::test::keep_me"), Some(1.5));
    assert_eq!(reloaded.duration_for("slip_digest::test::rules"), Some(12.5));

    for bad in [
        "[unknown]\n\"a\" = 1\n",
        "\"orphan\" = 1.0\n",
        "[durations]\n\"a\" = -1.0\n",
        "[durations]\n\"a\" = NaN\n",
        "[durations]\n\"a\" = inf\n",
        "[durations]\n\"a\" = 1.0\n\"a\" = 2.0\n",
        "[splits]\n\"a\" = 0\n",
        "[splits]\n\"a\" = 2.5\n",
        "[splits]\n\"a\" = 2\n\"a\" = 3\n",
        "[durations]\nnot_a_key_val_line\n",
    ] {
        assert!(ShardConfig::parse_toml(bad).is_err(), "must reject malformed TOML:\n{bad}");
    }
}

/// WP-213: `parse_test_list` and `partition_test_names` accept valid libtest
/// output and fail closed on non-libtest output, duplicates, or count mismatch.
#[test]
fn wp213_parse_test_list_and_partition_fail_closed() {
    let ok_std = "b_test: test\na_test: test\nbench_x: benchmark\n\n2 tests, 1 benchmark\n";
    assert_eq!(
        test_runner::parse_test_list(ok_std).unwrap(),
        vec!["a_test".to_owned(), "b_test".to_owned()]
    );
    let ok_empty = "\n0 tests, 0 benchmarks\n";
    assert!(test_runner::parse_test_list(ok_empty).unwrap().is_empty());

    for bad in [
        "not libtest output\n",
        "a: test\na: test\n",
        "a: test\n\n2 tests, 0 benchmarks\n",
        "a: test\n\n1 test, 0 benchmarks\nextra: test\n",
        ": test\n",
        // WP-213 fix round 1 (MF4): a summary line is required.
        "a: test\nb: test\n",
        "",
        "\n\n",
        "a: test\n\n1 test, 0 benchmarks\n1 test, 0 benchmarks\n",
        // A line that is not libtest's, before a summary that matches.
        "a: test\nnot libtest output\n\n1 test, 0 benchmarks\n",
    ] {
        assert!(test_runner::parse_test_list(bad).is_err(), "must reject `{bad}`");
    }

    assert!(test_runner::partition_test_names(&["a".to_owned()], 0).is_err());
    assert!(test_runner::partition_test_names(&["a".to_owned(), "a".to_owned()], 2).is_err());
}

/// WP-213: `list_binary_tests` executes `--list` against a real stub binary,
/// fails closed on non-zero exit, and `verify_shard_results_match_assigned`
/// accepts multi-slice runs while catching missing/extra slices.
#[test]
fn wp213_real_list_binary_tests_and_verify_shard_results() {
    let f = Fixture::new("list-bin");
    let ok_exe = script(
        &f,
        "bin/list_ok",
        "if [ \"$1\" = --list ]; then\n\
           echo 'mod_b::z: test'\n\
           echo 'mod_a::a: test'\n\
           echo ''\n\
           echo '2 tests, 0 benchmarks'\n\
           exit 0\n\
         fi\n\
         exit 1\n",
    );
    let spec = spec_for("list_ok", ok_exe);
    assert_eq!(
        test_runner::list_binary_tests(&spec, None).unwrap(),
        vec!["mod_a::a".to_owned(), "mod_b::z".to_owned()]
    );

    let bad_exe = script(&f, "bin/list_bad", "echo boom >&2; exit 2\n");
    assert!(test_runner::list_binary_tests(&spec_for("list_bad", bad_exe), None).is_err());

    // WP-213 fix round 1 (MF4 probes): a binary that ignores `--list` and
    // prints nothing (a custom harness), or prints names with no summary
    // line, or lists no tests, fails closed instead of reading as "no tests".
    for (name, body, why) in [
        ("list_silent", "exit 0\n", "no libtest summary line"),
        ("list_nosummary", "echo 'a: test'\necho 'b: test'\nexit 0\n", "no libtest summary line"),
        ("list_zero", "echo ''\necho '0 tests, 0 benchmarks'\nexit 0\n", "lists no tests"),
    ] {
        let exe = script(&f, &format!("bin/{name}"), body);
        let err = test_runner::list_binary_tests(&spec_for(name, exe), None).unwrap_err();
        assert!(err.contains(why), "{name}: {err}");
    }

    // Two slices of the same binary on one shard must verify cleanly.
    let mut s1 = named_spec("slip_kiln", "ranges");
    s1.name = "ranges [1/4]".to_owned();
    let mut s2 = named_spec("slip_kiln", "ranges");
    s2.name = "ranges [3/4]".to_owned();
    let assigned = vec![s1.clone(), s2.clone()];

    let mk_res = |s: &BinarySpec| BinaryResult {
        name: s.name.clone(),
        timing_key: s.timing_key.clone(),
        display_path: s.display_path.clone(),
        target_key: s.target_key.clone(),
        duration: Duration::from_millis(10),
        failure: None,
    };
    let good = RunSummary {
        ok: true,
        binaries_run: 2,
        longest: None,
        results: vec![mk_res(&s1), mk_res(&s2)],
        failures: Vec::new(),
    };
    assert!(test_runner::verify_shard_results_match_assigned(&good, &assigned).is_ok());

    // Duplicate slice instead of second distinct slice must fail.
    let dup = RunSummary {
        ok: true,
        binaries_run: 2,
        longest: None,
        results: vec![mk_res(&s1), mk_res(&s1)],
        failures: Vec::new(),
    };
    assert!(test_runner::verify_shard_results_match_assigned(&dup, &assigned).is_err());
}

/// WP-213 fix round 1 (SF1), fix round 2 (b): a counted binary's libtest
/// `--logfile` record must name each expected test once (`ok`, `failed` or
/// `ignored`) and nothing else; what the binary prints is not read.
#[test]
fn wp213_fr2b_check_logged_tests() {
    let names = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let abc = names(&["a", "b", "c"]);
    let ok = |want: &[String], log: &str| test_runner::check_logged_tests(want, Some(log));
    assert!(ok(&abc, "ok a\nignored c\nok b\n").is_ok());
    // Read after an exit status of 0 only: a failed test there is a
    // process ended with 0 after it (fix round 3).
    assert_eq!(
        ok(&abc, "failed b\nok c\nok a").unwrap_err(),
        "--logfile line 1: `b` failed, and the binary exited 0"
    );
    assert!(ok(&[], "").is_ok());
    assert!(ok(&names(&["m::t one"]), "ok m::t one\n").is_ok());
    // `#[ignore = "reason"]`: the reason, spaces and all, comes first.
    assert!(ok(&abc, "ok a\nignored: a reason, with spaces c\nok b\n").is_ok());
    assert!(ok(&abc, "ok a\nignored:  c\nok b\n").is_ok());
    assert!(ok(&names(&["b", "a b"]), "ignored: why a b\nok b\n").is_ok());
    for (want, log) in [
        (&abc, "ok a\nok b\n"),
        (&abc, "ok a\nok b\nok c\nok d\n"),
        (&abc, "ok a\nok b\nok b\nok c\n"),
        (&abc, "ok a\nok b\npassed c\n"),
        (&abc, "ok a\nok b\nok\n"),
        (&abc, "ok a\nok b\nignored: why z\n"),
        (&abc, "ok a\nok b\nignored:\n"),
        (&abc, "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n"),
        (&abc, ""),
    ] {
        assert!(ok(want, log).is_err(), "{want:?} must reject `{log}`");
    }
    let none = test_runner::check_logged_tests(&abc, None).unwrap_err();
    assert!(none.contains("expected 3 test(s), and libtest wrote no --logfile record"), "{none}");
    let short = ok(&abc, "ok a\nok z\n").unwrap_err();
    assert_eq!(
        short,
        "expected 3 test(s), libtest recorded 2; not run: `b`, `c`; not expected: `z`"
    );
}

/// WP-213 fix round 2 (N-B6): where `.cargo/` holds both `config` and
/// `config.toml`, cargo reads `config` (and warns), so the runner comes from
/// it; the same in `CARGO_HOME`. Every place cargo looks is a candidate the
/// gate pins, present or not.
#[test]
fn wp213_fr2_legacy_config_is_preferred() {
    let f = Fixture::new("runner-legacy");
    let legacy = script(&f, "bin/legacy", "exec \"$@\"\n");
    let toml = script(&f, "bin/toml", "exec \"$@\"\n");
    let env = vec![
        (OsString::from("CARGO_BUILD_TARGET"), OsString::from("x86_64-unknown-linux-gnu")),
        (OsString::from("PATH"), std::env::var_os("PATH").unwrap_or_default()),
    ];
    let runner = |path: &Path| format!("[target.'cfg(unix)']\nrunner = \"{}\"\n", path.display());
    for dir in [".cargo", "home"] {
        let g = Fixture::new("runner-legacy-dir");
        g.write(&format!("{dir}/config"), &runner(&legacy));
        g.write(&format!("{dir}/config.toml"), &runner(&toml));
        let home = g.path("home");
        assert_eq!(
            test_runner::resolve_runner(g.root(), Some(&home), &env).unwrap(),
            Some(vec![legacy.clone().into_os_string()]),
            "{dir}"
        );
    }
    let home = f.path("home");
    let candidates = test_runner::cargo_config_candidates(f.root(), Some(&home));
    assert_eq!(candidates[0], f.path(".cargo/config"));
    assert_eq!(candidates[1], f.path(".cargo/config.toml"));
    assert_eq!(candidates[candidates.len() - 2], home.join("config"));
    assert_eq!(candidates[candidates.len() - 1], home.join("config.toml"));
}
