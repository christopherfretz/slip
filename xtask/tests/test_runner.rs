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
use std::path::{Path, PathBuf};
use std::process::Command;
use xtask::test_runner::{self, BinarySpec, FailureReason, PackageMeta, WorkspaceMeta};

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
        executable: exe,
        args: Vec::new(),
        cwd: None,
        env: Vec::new(),
        env_remove: Vec::new(),
    }
}

/// WP-206 Tests item 1: the artifact parser picks exactly the test executables
/// (`profile.test == true` and non-null `executable`) out of a recorded Cargo
/// JSON stream fixture, while also recording `bin_exes` and `out_dirs` and
/// building accurate Cargo runtime environments.
#[test]
fn wp206_artifact_parser_picks_exact_test_executables() {
    let fixture = include_str!("fixtures/cargo_test_no_run.jsonl");
    let parsed = test_runner::parse_cargo_messages(fixture);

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

    let mut meta = WorkspaceMeta {
        target_directory: Some(PathBuf::from("/build/target")),
        packages: BTreeMap::new(),
    };
    meta.packages.insert(
        "path+file:///workspace/slip/crates/slip_kiln#0.0.0".to_owned(),
        PackageMeta {
            id: "path+file:///workspace/slip/crates/slip_kiln#0.0.0".to_owned(),
            name: "slip_kiln".to_owned(),
            version: "0.1.2-alpha.1+build".to_owned(),
            manifest_path: PathBuf::from("/workspace/slip/crates/slip_kiln/Cargo.toml"),
            authors: vec!["Alice".to_owned(), "Bob".to_owned()],
            description: Some("Kiln bridge".to_owned()),
            homepage: None,
            repository: Some("https://example.invalid/slip".to_owned()),
            license: Some("MIT OR Apache-2.0".to_owned()),
        },
    );
    meta.packages.insert(
        "path+file:///workspace/slip/crates/slip_cli#0.0.0".to_owned(),
        PackageMeta {
            id: "path+file:///workspace/slip/crates/slip_cli#0.0.0".to_owned(),
            name: "slip_cli".to_owned(),
            version: "0.0.0".to_owned(),
            manifest_path: PathBuf::from("/workspace/slip/crates/slip_cli/Cargo.toml"),
            authors: Vec::new(),
            description: None,
            homepage: None,
            repository: None,
            license: None,
        },
    );

    let specs = test_runner::build_specs(
        &parsed,
        &meta,
        OsStr::new("/usr/bin/cargo"),
        Path::new("/workspace/slip"),
        Path::new("/build/target"),
        &["SLIP_DIGEST_ONLY"],
    );
    assert_eq!(specs.len(), 4);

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
        env_map.get(OsStr::new("CARGO_TARGET_TMPDIR")),
        Some(&OsString::from("/build/target/tmp"))
    );

    let cli = &specs[3];
    let cli_env: BTreeMap<OsString, OsString> = cli.env.iter().cloned().collect();
    assert_eq!(
        cli_env.get(OsStr::new("CARGO_BIN_EXE_slip")),
        Some(&OsString::from("/build/target/debug/slip"))
    );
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

    // Each probe marks itself active, counts concurrent active files, sleeps
    // long enough for any excess concurrency to overlap, and removes its mark.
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
    let summary = test_runner::run_binaries(specs, &Pool::none(), 2, None, &mut out);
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
    let fifo = f.path("jobserver.fifo");
    let mkfifo = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(mkfifo.success());
    // Hold the FIFO open read+write so Linux keeps the token bytes buffered.
    let mut fifo_hold = OpenOptions::new().read(true).write(true).open(&fifo).unwrap();
    fifo_hold.write_all(b"+").unwrap();
    assert_eq!(jobserver::status(&fifo).unwrap(), 1);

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
    let summary = test_runner::run_binaries(fifo_specs, &pool, 8, None, &mut out);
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
    drop(fifo_hold);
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
    let summary = test_runner::run_binaries(specs, &Pool::none(), 2, None, &mut out);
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

/// WP-206 Tests item 4: a binary killed by a signal fails the step and names
/// the signal.
#[test]
fn wp206_signal_killed_binary_fails_step_and_names_signal() {
    let f = Fixture::new("signal-kill");
    let sigkill = script(&f, "bin/sigkill", "kill -9 $$\n");
    let sigterm = script(&f, "bin/sigterm", "kill -15 $$\n");

    let specs = vec![spec_for("sigkill", sigkill), spec_for("sigterm", sigterm)];
    let mut out = Vec::new();
    let summary = test_runner::run_binaries(specs, &Pool::none(), 2, None, &mut out);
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

    let mut out1 = Vec::new();
    let r1 = test_runner::run_binaries(s1, &Pool::none(), 2, None, &mut out1);
    let mut out2 = Vec::new();
    let r2 = test_runner::run_binaries(s2, &Pool::none(), 2, None, &mut out2);

    assert_eq!(r1.ok, r2.ok);
    assert!(!r1.ok);
    assert_eq!(r1.binaries_run, r2.binaries_run);
    let norm = |r: &test_runner::RunSummary| -> BTreeMap<String, Option<FailureReason>> {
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
    let summary = test_runner::run_binaries(
        vec![spec_for("testbin", bin.clone())],
        &Pool::none(),
        1,
        Some(&runner),
        &mut out,
    );
    let text = String::from_utf8(out).unwrap();
    assert!(summary.ok, "{text}");
    assert!(text.contains("inside testbin"), "{text}");
    let logged = std::fs::read_to_string(&log).unwrap();
    assert_eq!(logged.trim(), format!("WRAP:--tag {}", bin.display()));
}
