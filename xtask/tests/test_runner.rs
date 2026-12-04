//! Unit and integration tests for `xtask::test_runner` (`docs/wp/WP-206.md`).

#![cfg(unix)]

mod common;

use common::Fixture;
use slip_exec::jobserver::{self, Pool};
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
    self, BinarySpec, ConcurrencyLimit, FailureReason, PackageMeta, RunOptions, RunSummary,
    TargetKey, WorkspaceMeta,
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
        replace_env: false,
        has_runner: false,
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
        packages: BTreeMap::new(),
    };
    meta.packages.insert(
        kiln_id.clone(),
        PackageMeta {
            id: kiln_id,
            name: "slip_kiln".to_owned(),
            manifest_path: PathBuf::from("/workspace/slip/crates/slip_kiln/Cargo.toml"),
        },
    );
    meta.packages.insert(
        cli_id.clone(),
        PackageMeta {
            id: cli_id.clone(),
            name: "slip_cli".to_owned(),
            manifest_path: PathBuf::from("/workspace/slip/crates/slip_cli/Cargo.toml"),
        },
    );
    (meta, cli_id)
}

fn synthetic_captures_for(
    parsed: &test_runner::ParsedBuild,
) -> Vec<test_runner::CapturedInvocation> {
    parsed
        .tests
        .iter()
        .map(|art| test_runner::CapturedInvocation {
            executable: art.executable.clone(),
            args: vec![OsString::from("--show-output")],
            cwd: art.manifest_path.parent().unwrap().to_path_buf(),
            env: vec![(OsString::from("CARGO_PKG_NAME"), OsString::from(&art.target_name))],
        })
        .collect()
}

/// WP-206 Tests item 1 & Design 258r: the artifact parser picks exactly the
/// test executables (`profile.test == true` and non-null `executable`) out of
/// a recorded Cargo JSON stream fixture, and `build_deferred_specs` pairs
/// postponed `ci-run-test` records verbatim (including optional runner prefix
/// words and `runner_desc`).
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

    let (meta, _) = fixture_workspace_meta();
    let batch = test_runner::build_deferred_specs(
        &parsed,
        synthetic_captures_for(&parsed),
        &meta,
        Path::new("/workspace/slip"),
    )
    .unwrap();
    assert_eq!(batch.specs.len(), 4);
    assert_eq!(batch.runner_desc, "none");

    let ranges = &batch.specs[1];
    assert_eq!(ranges.name, "ranges");
    assert_eq!(ranges.timing_key, "slip_kiln::test::ranges");
    assert_eq!(ranges.cwd, Some(PathBuf::from("/workspace/slip/crates/slip_kiln")));
    assert!(ranges.replace_env);
    assert!(!ranges.has_runner);
    let env_map: BTreeMap<OsString, OsString> = ranges.env.iter().cloned().collect();
    assert_eq!(env_map.get(OsStr::new("CARGO_PKG_NAME")), Some(&OsString::from("ranges")));

    // Records preceded by a runner prefix report `has_runner == true` and the
    // exact space-joined runner words in `runner_desc`.
    let wrapped: Vec<test_runner::CapturedInvocation> = parsed
        .tests
        .iter()
        .map(|art| test_runner::CapturedInvocation {
            executable: PathBuf::from("/usr/local/bin/capped-run.sh"),
            args: vec![
                OsString::from("--tag"),
                art.executable.as_os_str().to_os_string(),
                OsString::from("--show-output"),
            ],
            cwd: art.manifest_path.parent().unwrap().to_path_buf(),
            env: Vec::new(),
        })
        .collect();
    let batch_with_runner =
        test_runner::build_deferred_specs(&parsed, wrapped, &meta, Path::new("/workspace/slip"))
            .unwrap();
    assert_eq!(batch_with_runner.runner_desc, "/usr/local/bin/capped-run.sh --tag");
    assert!(batch_with_runner.specs.iter().all(|s| s.has_runner));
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
    let summary = test_runner::run_binaries(Vec::new(), &Pool::none(), 2, &mut out);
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

/// Shared explicit per-job FIFO barrier harness (WP-229 / WP-235): guarantees
/// exact concurrent overlap up to `expected_cap` and exposes any scheduler
/// exceeding `expected_cap`, with zero wall-clock overlap sleeps.
#[allow(clippy::too_many_lines, reason = "explicit FIFO barrier watcher and RAII release guard")]
fn run_gated_concurrency(
    f: &Fixture,
    tag: &str,
    ids: &[String],
    expected_cap: usize,
    pool: &Pool,
    max_parallel: usize,
) -> (RunSummary, usize, usize) {
    use std::collections::BTreeSet;

    let active = f.path(&format!("{tag}-active"));
    let peaks = f.path(&format!("{tag}-peaks"));
    let release = f.path(&format!("{tag}-release"));
    std::fs::create_dir_all(&active).unwrap();
    std::fs::create_dir_all(&peaks).unwrap();
    std::fs::create_dir_all(&release).unwrap();

    for id in ids {
        let p = release.join(id);
        let st = Command::new("mkfifo").arg(&p).status().unwrap();
        assert!(st.success(), "mkfifo {}", p.display());
    }

    let probe = script(
        f,
        &format!("bin/probe-{tag}"),
        &format!(
            "set -eu\n\
             id=\"$1\"\n\
             mark=\"{active}/$id\"\n\
             : > \"$mark\"\n\
             read -r _ < \"{release}/$id\"\n\
             n=$(ls -1 \"{active}\" | wc -l | tr -d ' ')\n\
             echo \"$n\" > \"{peaks}/$id\"\n\
             rm -f \"$mark\"\n\
             echo \"ok $id\"\n",
            active = active.display(),
            peaks = peaks.display(),
            release = release.display(),
        ),
    );

    let specs: Vec<BinarySpec> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let mut s = spec_for(&format!("{tag}{i}"), probe.clone());
            s.args = vec![OsString::from(id)];
            s
        })
        .collect();

    let active_dir = active.clone();
    let release_dir = release.clone();
    let ids_owned = ids.to_vec();
    let watcher = std::thread::spawn(move || {
        // N-2 (WP-229 FR1): RAII guard ensures every remaining per-job FIFO is
        // opened and released if the watcher unwinds on panic, so
        // `run_binaries_with_options` can never hang on a failed assertion.
        struct GateReleaseGuard {
            release_dir: PathBuf,
            ids: Vec<String>,
            released: BTreeSet<String>,
        }
        impl Drop for GateReleaseGuard {
            fn drop(&mut self) {
                for id in &self.ids {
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

        let total = ids_owned.len();
        let mut guard = GateReleaseGuard { release_dir, ids: ids_owned, released: BTreeSet::new() };
        let mut peak_observed = 0usize;

        let active_ids = || -> Vec<String> {
            let mut list: Vec<String> = std::fs::read_dir(&active_dir)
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
                unreleased_active =
                    cur.into_iter().filter(|id| !guard.released.contains(id)).collect();
                if unreleased_active.len() >= want || Instant::now() >= fill_deadline {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(
                !unreleased_active.is_empty(),
                "hung waiting for any gated job to become active (released={:?})",
                guard.released
            );
            // While `want == expected_cap` jobs are held and more are queued,
            // observe briefly so a scheduler ignoring the concurrency cap has
            // time to illegally launch a (cap + 1)th binary.
            if unreleased_active.len() >= expected_cap && remaining > expected_cap {
                let hold_until = Instant::now() + Duration::from_millis(80);
                while Instant::now() < hold_until {
                    peak_observed = peak_observed.max(active_ids().len());
                    if peak_observed > expected_cap {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            let victim = unreleased_active[0].clone();
            guard.released.insert(victim.clone());
            let mut w =
                OpenOptions::new().write(true).open(guard.release_dir.join(&victim)).unwrap();
            w.write_all(b"go\n").unwrap();
            drop(w);
            let exit_deadline = Instant::now() + Duration::from_mins(1);
            while active_dir.join(&victim).exists() {
                peak_observed = peak_observed.max(active_ids().len());
                assert!(
                    Instant::now() < exit_deadline,
                    "hung waiting for released job {victim} to clear active mark (60s backstop)"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        peak_observed
    });

    let mut out = Vec::new();
    let mut opts = RunOptions::new(max_parallel);
    opts.scratch_base = Some(f.root());
    let summary = test_runner::run_binaries_with_options(specs, pool, &opts, &mut out);
    let watcher_peak = watcher.join().unwrap();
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
    let f = Fixture::new("mf1-16tok");
    let (fifo, _hold) = mkfifo(&f, "js16.fifo", 16);
    let (pool, cap) =
        test_runner::resolve_pool(Some(&format!("--jobserver-auth=fifo:{}", fifo.display())), 4);
    assert_eq!(cap, 4);
    let ids16: Vec<String> = (0..12).map(|i| format!("p{i}")).collect();
    let (summary, probe_peak, watcher_peak) =
        run_gated_concurrency(&f, "tok16", &ids16, 4, &pool, cap);
    assert!(summary.ok);
    assert_eq!(summary.binaries_run, 12);
    assert_eq!(jobserver::status(&fifo).unwrap(), 16, "all 16 tokens returned");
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
        run_gated_concurrency(&f, "tok0", &ids0, 1, &pool0, cap0);
    assert!(s0.ok);
    assert_eq!(s0.binaries_run, 3);
    assert_eq!(probe_peak0.max(watcher_peak0), 1, "0-token FIFO must run sequentially");
    assert_eq!(jobserver::status(&fifo0).unwrap(), 0);
}

/// WP-206 Tests item 2 (and Mutation 2 kill): the scheduler runs at most N
/// binaries concurrently, both with `Pool::none()` and with a FIFO jobserver,
/// and returns every jobserver token on completion. Uses explicit per-job FIFO
/// barriers (WP-229) so concurrency overlap never depends on wall-clock sleeps.
#[test]
#[allow(clippy::too_many_lines, reason = "explicit FIFO barrier harness for both pool modes")]
fn wp206_scheduler_respects_max_concurrency_and_jobserver_tokens() {
    use std::collections::BTreeSet;

    let f = Fixture::new("concurrency");
    let active = f.path("active");
    let peaks = f.path("peaks");
    let release = f.path("release");
    std::fs::create_dir_all(&active).unwrap();
    std::fs::create_dir_all(&peaks).unwrap();
    std::fs::create_dir_all(&release).unwrap();

    let make_gate_fifo = |id: &str| {
        let p = release.join(id);
        let st = Command::new("mkfifo").arg(&p).status().unwrap();
        assert!(st.success(), "mkfifo {}", p.display());
    };

    let probe = script(
        &f,
        "bin/probe",
        &format!(
            "set -eu\n\
             id=\"$1\"\n\
             mark=\"{active}/$id\"\n\
             : > \"$mark\"\n\
             read -r _ < \"{release}/$id\"\n\
             n=$(ls -1 \"{active}\" | wc -l | tr -d ' ')\n\
             echo \"$n\" > \"{peaks}/$id\"\n\
             rm -f \"$mark\"\n\
             echo \"ok $id\"\n",
            active = active.display(),
            peaks = peaks.display(),
            release = release.display(),
        ),
    );

    let drive_gates = |ids: &[String], expected_cap: usize| -> usize {
        // N-2 (WP-229 FR1): RAII guard ensures every remaining per-job FIFO is
        // opened and released if the watcher unwinds on panic, so
        // `run_binaries_with_options` can never hang on a failed assertion.
        struct GateReleaseGuard {
            release_dir: PathBuf,
            ids: Vec<String>,
            released: BTreeSet<String>,
        }
        impl Drop for GateReleaseGuard {
            fn drop(&mut self) {
                for id in &self.ids {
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

        let active_dir = active.clone();
        let total = ids.len();
        let mut guard = GateReleaseGuard {
            release_dir: release.clone(),
            ids: ids.to_vec(),
            released: BTreeSet::new(),
        };
        let mut peak_observed = 0usize;

        let active_ids = || -> Vec<String> {
            let mut list: Vec<String> = std::fs::read_dir(&active_dir)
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
            // Wait up to 10s for `want` concurrent binaries to enter `active/`.
            // If a sequential mutant caps concurrency at 1, this times out and
            // releases the single active job so `peak_observed == 1` fails cleanly.
            let fill_deadline = Instant::now() + Duration::from_mins(1);
            let mut unreleased_active: Vec<String>;
            loop {
                let cur = active_ids();
                peak_observed = peak_observed.max(cur.len());
                unreleased_active =
                    cur.into_iter().filter(|id| !guard.released.contains(id)).collect();
                if unreleased_active.len() >= want || Instant::now() >= fill_deadline {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(
                !unreleased_active.is_empty(),
                "timed out waiting for any gated job to become active (released={:?})",
                guard.released
            );
            // While `want == expected_cap` jobs are held and more are queued,
            // observe briefly so a scheduler ignoring the concurrency cap has
            // time to illegally launch a (cap + 1)th binary.
            if unreleased_active.len() >= expected_cap && remaining > expected_cap {
                let hold_until = Instant::now() + Duration::from_millis(80);
                while Instant::now() < hold_until {
                    peak_observed = peak_observed.max(active_ids().len());
                    if peak_observed > expected_cap {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            let victim = unreleased_active[0].clone();
            guard.released.insert(victim.clone());
            let mut w =
                OpenOptions::new().write(true).open(guard.release_dir.join(&victim)).unwrap();
            w.write_all(b"go\n").unwrap();
            drop(w);
            let exit_deadline = Instant::now() + Duration::from_mins(1);
            while active_dir.join(&victim).exists() {
                peak_observed = peak_observed.max(active_ids().len());
                assert!(
                    Instant::now() < exit_deadline,
                    "timed out waiting for released job {victim} to clear active mark"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        peak_observed
    };

    // 1. Cap N = 2 without jobserver over 6 binaries.
    let ids1: Vec<String> = (0..6).map(|i| format!("j{i}")).collect();
    for id in &ids1 {
        make_gate_fifo(id);
    }
    let specs: Vec<BinarySpec> = ids1
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let mut s = spec_for(&format!("job{i}"), probe.clone());
            s.args = vec![OsString::from(id)];
            s
        })
        .collect();

    let (summary, watcher_peak) = std::thread::scope(|scope| {
        let watcher = scope.spawn(|| drive_gates(&ids1, 2));
        let mut out = Vec::new();
        let mut opts = RunOptions::new(2);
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
             read -r _ < \"{release}/$id\"\n\
             n=$(ls -1 \"{active}\" | wc -l | tr -d ' ')\n\
             echo \"$n\" > \"{peaks}/$id\"\n\
             rm -f \"$mark\"\n\
             exit 7\n",
            active = active.display(),
            peaks = peaks.display(),
            release = release.display(),
        ),
    );

    let ids2: Vec<String> =
        ["f0", "ffail", "f1", "f2", "f3"].iter().map(|s| (*s).to_owned()).collect();
    for id in &ids2 {
        make_gate_fifo(id);
    }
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

    let (summary, fifo_watcher_peak) = std::thread::scope(|scope| {
        let watcher = scope.spawn(|| drive_gates(&ids2, 2));
        let mut out = Vec::new();
        let mut opts = RunOptions::new(8);
        opts.scratch_base = Some(f.root());
        let summary = test_runner::run_binaries_with_options(fifo_specs, &pool, &opts, &mut out);
        let peak = watcher.join().unwrap();
        (summary, peak)
    });
    assert!(!summary.ok);
    assert_eq!(summary.binaries_run, 5);
    assert_eq!(jobserver::status(&fifo).unwrap(), 1, "all jobserver tokens must be returned");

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
    let mut opts = RunOptions::new(4);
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
    let mut child = cmd.spawn().unwrap();

    // Wait until all required binaries have explicitly signalled readiness
    // (and in race-finish mode, the anchor is live while fast jobs have begun
    // churning through spawns/completions, so the probe cannot finish early).
    let deadline = Instant::now() + Duration::from_mins(1);
    loop {
        if let Some(st) = child.try_wait().unwrap() {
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
    let mut opts = RunOptions::new(2);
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
    let mut opts = RunOptions::new(2);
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
    let mut opts = RunOptions::new(3);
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

/// SF3: exits > 128 under a runner wrapper (such as `capped-run.sh`, marked by
/// `has_runner == true`) decode as the underlying signal and name it; normal
/// exits and non-runner exits stay `ExitCode`.
#[test]
fn wp206_runner_decodes_signal_exits_above_128() {
    let f = Fixture::new("sf3-runner-sig");
    // Simulates `capped-run.sh`: runs the binary and returns 128+sig as exit code.
    let wrapper = script(&f, "bin/wrap", "\"$@\"\nrc=$?\nexit $rc\n");
    let e137 = script(&f, "bin/e137", "exit 137\n");
    let e139 = script(&f, "bin/e139", "exit 139\n");
    let e143 = script(&f, "bin/e143", "exit 143\n");
    let e101 = script(&f, "bin/e101", "exit 101\n");

    let make_spec = |name: &str, bin: &Path| {
        let mut s = spec_for(name, wrapper.clone());
        s.args = vec![bin.as_os_str().to_os_string()];
        s.has_runner = true;
        s
    };

    let mut out = Vec::new();
    let mut opts = RunOptions::new(4);
    opts.scratch_base = Some(f.root());
    let s = test_runner::run_binaries_with_options(
        vec![
            make_spec("e137", &e137),
            make_spec("e139", &e139),
            make_spec("e143", &e143),
            make_spec("e101", &e101),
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

    // Without a runner (`has_runner == false`), exit 137 stays ExitCode(137).
    let mut out2 = Vec::new();
    let mut opts2 = RunOptions::new(1);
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
///
/// WP-235: structural liveness + explicit FIFO gate synchronisation (zero
/// wall-clock timing assertions or ordering sleeps).
#[test]
#[allow(clippy::too_many_lines, reason = "four sequential SF4 checks with RAII gate cleanup")]
fn wp206_file_output_no_pipe_stall_large_output_and_heartbeat() {
    struct OrphanCleanup {
        gate: PathBuf,
        pid_file: PathBuf,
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
            self.release();
            if let Ok(text) = std::fs::read_to_string(&self.pid_file)
                && let Ok(pid) = text.trim().parse::<u32>()
            {
                let _ = Command::new("kill")
                    .args(["-9", &pid.to_string()])
                    .stderr(Stdio::null())
                    .status();
            }
        }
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
            if self.gate.is_some() && String::from_utf8_lossy(&self.buf).contains("still running (")
            {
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

    let f = Fixture::new("sf4-files");
    let scratch = f.path("scratch");
    std::fs::create_dir_all(&scratch).unwrap();

    // 1. Orphaned grandchild holding stdout/stderr must NOT delay completion.
    // The grandchild blocks on `orphan.gate` while holding inherited stdout/stderr;
    // the parent waits until the grandchild records its PID and exits 0.
    // `run_binaries_with_options` MUST return while the grandchild is STILL ALIVE.
    let orphan_gate = f.path("orphan.gate");
    let orphan_pid_file = f.path("orphan.pid");
    let st = Command::new("mkfifo").arg(&orphan_gate).status().unwrap();
    assert!(st.success(), "mkfifo orphan.gate");
    let mut orphan_guard = OrphanCleanup {
        gate: orphan_gate.clone(),
        pid_file: orphan_pid_file.clone(),
        released: false,
    };
    let orphan_marker = format!("sf4-orphan-{}", std::process::id());
    let orphan = script(
        &f,
        "bin/orphan",
        &format!(
            "sh -c 'echo $$ > \"{pid}\"; read -r _ < \"{gate}\"' \"{marker}\" &\n\
             while [ ! -s \"{pid}\" ]; do :; done\n\
             echo parent-done\n\
             exit 0\n",
            pid = orphan_pid_file.display(),
            gate = orphan_gate.display(),
            marker = orphan_marker,
        ),
    );
    let scratch_for_thread = scratch.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let mut opts = RunOptions::new(1);
        opts.scratch_base = Some(&scratch_for_thread);
        let s = test_runner::run_binaries_with_options(
            vec![spec_for("orphan", orphan)],
            &Pool::none(),
            &opts,
            &mut out,
        );
        let _ = tx.send((s, out));
    });
    let (s, out) = rx
        .recv_timeout(Duration::from_mins(1))
        .expect("runner hung waiting for orphaned grandchild holding stdout/stderr (60s backstop)");
    let text = String::from_utf8(out).unwrap();
    assert!(s.ok, "{text}");
    assert!(text.contains("parent-done"), "{text}");
    // Structural proof: the grandchild is STILL alive and blocked on `orphan_gate`
    // after `run_binaries_with_options` already returned!
    let gpid: u32 = std::fs::read_to_string(&orphan_pid_file).unwrap().trim().parse().unwrap();
    assert!(
        pid_alive_with_marker(gpid, &orphan_marker),
        "orphaned grandchild {gpid} should still be alive and blocked on gate when runner returned"
    );
    orphan_guard.release();
    let g_deadline = Instant::now() + Duration::from_mins(1);
    while pid_alive_with_marker(gpid, &orphan_marker) {
        assert!(Instant::now() < g_deadline, "released orphan grandchild {gpid} hung");
        std::thread::sleep(Duration::from_millis(5));
    }

    let mut opts = RunOptions::new(1);
    opts.scratch_base = Some(&scratch);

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
    // `slow` waits on `hb.gate`, which `HeartbeatGateWriter` releases as soon
    // as the runner writes `"still running ("` — guaranteeing a heartbeat fires
    // regardless of host load (WP-235: no ordering sleep).
    let hb_gate = f.path("hb.gate");
    let st = Command::new("mkfifo").arg(&hb_gate).status().unwrap();
    assert!(st.success(), "mkfifo hb.gate");
    let slow =
        script(&f, "bin/slow", &format!("read -r _ < \"{}\"\necho slow-ok\n", hb_gate.display()));
    let scratch_hb = scratch.clone();
    let hb_gate_for_thread = hb_gate.clone();
    let (tx_hb, rx_hb) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut writer = HeartbeatGateWriter { buf: Vec::new(), gate: Some(hb_gate_for_thread) };
        let mut opts_hb = RunOptions::new(1);
        opts_hb.scratch_base = Some(&scratch_hb);
        opts_hb.heartbeat = Duration::from_millis(50);
        let s_hb = test_runner::run_binaries_with_options(
            vec![spec_for("slow", slow)],
            &Pool::none(),
            &opts_hb,
            &mut writer,
        );
        let buf = std::mem::take(&mut writer.buf);
        let _ = tx_hb.send((s_hb, buf));
    });
    let (s_hb, out_hb) = rx_hb
        .recv_timeout(Duration::from_mins(1))
        .expect("heartbeat sub-test hung (heartbeat never fired within 60s)");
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

    let mut opts = RunOptions::new(2);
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

/// WP-206 Deliverable 1 & Design 258r: `runner_env_var` names
/// `CARGO_TARGET_<TRIPLE>_RUNNER`, and a deferred record preceded by a runner
/// executes the runner verbatim (including bare-name `PATH` lookup from the
/// record's own `PATH`).
#[test]
fn wp206_runner_wrapper_wraps_test_binaries() {
    assert_eq!(
        test_runner::runner_env_var("aarch64-unknown-linux-gnu"),
        "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER"
    );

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

    let mut spec = spec_for("testbin", PathBuf::from("wrapper"));
    spec.args = vec![OsString::from("--tag"), bin.as_os_str().to_os_string()];
    spec.env = vec![(OsString::from("PATH"), wrapper.parent().unwrap().as_os_str().to_os_string())];
    spec.replace_env = true;
    spec.has_runner = true;

    let mut out = Vec::new();
    let mut opts = RunOptions::new(1);
    opts.scratch_base = Some(f.root());
    let summary =
        test_runner::run_binaries_with_options(vec![spec], &Pool::none(), &opts, &mut out);
    let text = String::from_utf8(out).unwrap();
    assert!(summary.ok, "{text}");
    assert!(text.contains("inside testbin"), "{text}");
    let logged = std::fs::read_to_string(&log).unwrap();
    assert_eq!(logged.trim(), format!("WRAP:--tag {}", bin.display()));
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
    let mut opts = RunOptions::new(1);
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
        let mut opts = RunOptions::new(1);
        opts.scratch_base = Some(&scratch);
        let summary = test_runner::run_binaries_with_options(specs, &Pool::none(), &opts, &mut out);
        assert_eq!(summary.ok, label == "pass", "{label}");
        let leftovers: Vec<_> = std::fs::read_dir(&scratch).unwrap().flatten().collect();
        assert!(leftovers.is_empty(), "{label}: leftover scratch entries: {leftovers:?}");
    }
}

/// MF-A: `target_triple_with_env` consults only its explicit env slice and
/// never leaks ambient process `PATH` or `CARGO_BUILD_TARGET`.
#[test]
fn wp206_mfa_target_triple_does_not_leak_ambient_env() {
    assert_eq!(test_runner::target_triple_with_env(&[]), None);
    assert_eq!(
        test_runner::target_triple_with_env(&[(
            OsString::from("CARGO_BUILD_TARGET"),
            OsString::from("wasm32-unknown-unknown"),
        )]),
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
        replace_env: false,
        has_runner: false,
    };
    let mut out = Vec::new();
    let mut opts = RunOptions::new(1);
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
    let st = child.wait().unwrap();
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

/// WP-258 (Design 258r §9): duplicate, unmatched, ambiguous, or corrupt
/// postponed records are refused by `read_capture_dir` and
/// `build_deferred_specs`, while missing members of `E` (run in place by Cargo)
/// are accepted and mixed runners report `runner_desc == "mixed"`.
#[test]
fn wp258_duplicate_record_is_refused() {
    let f = Fixture::new("wp258-dup-record");
    let cap_dir = f.path("caps");
    std::fs::create_dir_all(&cap_dir).unwrap();

    let inv_a = test_runner::CapturedInvocation {
        executable: PathBuf::from("/t/debug/deps/a-1111"),
        args: vec![OsString::from("--exact"), OsString::from("foo")],
        cwd: PathBuf::from("/w/a"),
        env: vec![
            (OsString::from("CARGO_PKG_NAME"), OsString::from("a")),
            (OsString::from("OUT_DIR"), OsString::from("/t/build/a-1/out")),
        ],
    };
    let inv_b = test_runner::CapturedInvocation {
        executable: PathBuf::from("/t/debug/deps/b-2222"),
        args: Vec::new(),
        cwd: PathBuf::from("/w/b"),
        env: vec![
            (OsString::from("CARGO_PKG_NAME"), OsString::from("b")),
            (OsString::from("OUT_DIR"), OsString::from("/t/build/b-2/out")),
        ],
    };
    let p0 = test_runner::write_capture_record_atomic(&cap_dir, &inv_a).unwrap();
    let p1 = test_runner::write_capture_record_atomic(&cap_dir, &inv_b).unwrap();
    assert!(p0.file_name().unwrap().to_str().unwrap() < p1.file_name().unwrap().to_str().unwrap());
    let read_back = test_runner::read_capture_dir(&cap_dir).unwrap();
    assert_eq!(read_back, vec![inv_a.clone(), inv_b]);

    // Corrupt / truncated / trailing-byte records fail closed.
    let valid_bytes = test_runner::encode_capture_record(&inv_a).unwrap();
    assert!(test_runner::parse_capture_record(b"BADMAGIC").is_err());
    assert!(test_runner::parse_capture_record(&valid_bytes[..valid_bytes.len() - 1]).is_err());
    let mut with_trailing = valid_bytes;
    with_trailing.push(0x42);
    assert!(test_runner::parse_capture_record(&with_trailing).is_err());

    // Unexpected file in capture dir fails closed.
    let stray = cap_dir.join("stray.txt");
    std::fs::write(&stray, "oops").unwrap();
    assert!(test_runner::read_capture_dir(&cap_dir).is_err());
    std::fs::remove_file(&stray).unwrap();

    let fixture = include_str!("fixtures/cargo_test_no_run.jsonl");
    let parsed = test_runner::parse_cargo_messages(fixture).unwrap();
    let (meta, _) = fixture_workspace_meta();

    // Missing member of E is allowed (Cargo ran it in place under a triple runner).
    let mut subset = synthetic_captures_for(&parsed);
    subset.pop();
    let sub_batch =
        test_runner::build_deferred_specs(&parsed, subset, &meta, Path::new("/workspace/slip"))
            .unwrap();
    assert_eq!(sub_batch.specs.len(), 3);

    // Duplicate record naming the same member of E (bare or runner-wrapped) is refused.
    let mut dup_caps = synthetic_captures_for(&parsed);
    let extra_dup = dup_caps[0].clone();
    dup_caps.push(extra_dup);
    let err =
        test_runner::build_deferred_specs(&parsed, dup_caps, &meta, Path::new("/workspace/slip"))
            .unwrap_err();
    assert!(err.contains("duplicate postponed record"), "{err}");

    // Duplicate where second record wraps the same E member with a runner is also refused.
    let mut dup_wrapped = synthetic_captures_for(&parsed);
    let target_exe = dup_wrapped[1].executable.clone();
    dup_wrapped.push(test_runner::CapturedInvocation {
        executable: PathBuf::from("/usr/bin/env"),
        args: vec![target_exe.into_os_string()],
        cwd: PathBuf::from("/workspace/slip"),
        env: Vec::new(),
    });
    let err = test_runner::build_deferred_specs(
        &parsed,
        dup_wrapped,
        &meta,
        Path::new("/workspace/slip"),
    )
    .unwrap_err();
    assert!(err.contains("duplicate postponed record"), "{err}");

    // Unmatched record (no arg in E) is refused.
    let unmatched = vec![test_runner::CapturedInvocation {
        executable: PathBuf::from("/tmp/not-in-e"),
        args: Vec::new(),
        cwd: PathBuf::from("/workspace/slip"),
        env: Vec::new(),
    }];
    let err =
        test_runner::build_deferred_specs(&parsed, unmatched, &meta, Path::new("/workspace/slip"))
            .unwrap_err();
    assert!(err.contains("does not match any test executable"), "{err}");

    // Ambiguous record (two args in E) is refused.
    let ambiguous = vec![test_runner::CapturedInvocation {
        executable: parsed.tests[0].executable.clone(),
        args: vec![parsed.tests[1].executable.as_os_str().to_os_string()],
        cwd: PathBuf::from("/workspace/slip"),
        env: Vec::new(),
    }];
    let err =
        test_runner::build_deferred_specs(&parsed, ambiguous, &meta, Path::new("/workspace/slip"))
            .unwrap_err();
    assert!(err.contains("matched 2 test executables"), "{err}");

    // Mixed runners across records report `runner_desc == "mixed"`.
    let mut mixed = synthetic_captures_for(&parsed);
    let orig_exe = mixed[0].executable.clone();
    mixed[0].executable = PathBuf::from("/bin/runner-a");
    mixed[0].args.insert(0, orig_exe.into_os_string());
    let mixed_batch =
        test_runner::build_deferred_specs(&parsed, mixed, &meta, Path::new("/workspace/slip"))
            .unwrap();
    assert_eq!(mixed_batch.runner_desc, "mixed");
}

/// WP-258 (Design 258r §9): `is_safe_runner_path` accepts only ASCII
/// alphanumeric + `/ . _ - +` (and rejects empty, spaces, quotes, non-ASCII),
/// and `generate_step_nonce` + `sentinel_cfg_override` produce distinct
/// non-colliding per-step `cfg(not(slip_ci_<nonce>))` keys.
#[test]
fn wp258_sentinel_key_cannot_collide() {
    assert!(test_runner::is_safe_runner_path(Path::new("/build/wp-258_target/debug/xtask+1.0")));
    for unsafe_p in [
        "",
        "/tmp/with space/xtask",
        "/tmp/with\u{a0}nbsp/xtask",
        "/tmp/with'quote/xtask",
        "/tmp/with\"dquote/xtask",
        "/tmp/with=eq/xtask",
        "/tmp/with\\bs/xtask",
    ] {
        assert!(
            !test_runner::is_safe_runner_path(Path::new(unsafe_p)),
            "unsafe path must be rejected: {unsafe_p:?}"
        );
    }

    let mut nonces = std::collections::BTreeSet::new();
    for _ in 0..32 {
        let n = xtask::ci::generate_step_nonce();
        assert_eq!(n.len(), 16, "nonce must be 16 hex digits: {n}");
        assert!(n.bytes().all(|b| b.is_ascii_hexdigit()), "non-hex nonce: {n}");
        assert!(nonces.insert(n.clone()), "nonce collided: {n}");
        let cfg = xtask::ci::sentinel_cfg_override("/opt/xtask", &n);
        assert_eq!(
            cfg,
            format!("target.'cfg(not(slip_ci_{n}))'.runner=['/opt/xtask','ci-run-test']")
        );
    }
}

/// WP-258 FR3 variant probe (unit level): replaying a bare program name with
/// `replace_env: true` resolves the program on the record's `PATH` (in
/// `spec.cwd`), NOT the gate's `base_env` `PATH`, and preserves `argv[0]`.
#[test]
fn wp258_replay_uses_record_path_not_gate_path() {
    let f = Fixture::new("replay-rec-path");
    let gate_dir = f.path("gate-bin");
    let rec_dir = f.path("rec-bin");
    let pkg_dir = f.path("pkg");
    std::fs::create_dir_all(&gate_dir).unwrap();
    std::fs::create_dir_all(&rec_dir).unwrap();
    std::fs::create_dir_all(&pkg_dir).unwrap();

    // Gate PATH has a passing runner; record PATH has a failing runner.
    let _gate_runner = script(&f, "gate-bin/wp258-unit-runner", "exit 0\n");
    let _rec_runner = script(&f, "rec-bin/wp258-unit-runner", "echo FROM_REC\nexit 7\n");

    let mut spec = spec_for("rec-path-test", PathBuf::from("wp258-unit-runner"));
    spec.cwd = Some(pkg_dir);
    spec.env = vec![(OsString::from("PATH"), rec_dir.as_os_str().to_os_string())];
    spec.replace_env = true;
    spec.has_runner = true;

    let gate_env = vec![(OsString::from("PATH"), gate_dir.as_os_str().to_os_string())];
    let mut out = Vec::new();
    let mut opts = RunOptions::new(1);
    opts.scratch_base = Some(f.root());
    opts.base_env = &gate_env;
    let summary =
        test_runner::run_binaries_with_options(vec![spec], &Pool::none(), &opts, &mut out);
    let text = String::from_utf8(out).unwrap();
    assert!(!summary.ok, "record PATH runner (exit 7) must win over gate PATH (exit 0):\n{text}");
    assert!(text.contains("FROM_REC"), "{text}");
}
