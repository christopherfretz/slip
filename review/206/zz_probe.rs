//! Reviewer probes for WP-206 (untracked, deleted after the review).
#![cfg(unix)]

mod common;

use common::Fixture;
use slip_exec::jobserver::{self, Pool};
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use xtask::test_runner::{self, BinarySpec, FailureReason};

fn script(f: &Fixture, rel: &str, body: &str) -> PathBuf {
    let full = format!("#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n{body}");
    f.write(rel, &full);
    let path = f.path(rel);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    common::wait_executable(&path);
    path
}

fn spec(name: &str, exe: PathBuf) -> BinarySpec {
    BinarySpec {
        name: name.to_owned(),
        timing_key: format!("pkg::test::{name}"),
        display_path: format!("tests/{name}.rs"),
        executable: exe,
        args: Vec::new(),
        cwd: None,
        env: Vec::new(),
        env_remove: Vec::new(),
    }
}

fn run(specs: Vec<BinarySpec>, runner: Option<&[OsString]>) -> (test_runner::RunSummary, String) {
    let mut out = Vec::new();
    let s = test_runner::run_binaries(specs, &Pool::none(), 4, runner, &mut out);
    (s, String::from_utf8_lossy(&out).into_owned())
}

#[test]
fn zz_p1_segv_abrt_fail() {
    let f = Fixture::new("zz-p1");
    let segv = script(&f, "bin/segv", "kill -SEGV $$\n");
    let abrt = script(&f, "bin/abrt", "kill -ABRT $$\n");
    let (s, text) = run(vec![spec("segv", segv), spec("abrt", abrt)], None);
    eprintln!("{text}");
    assert!(!s.ok);
    assert!(s.failures.iter().any(|(n, _, r)| n == "segv" && *r == FailureReason::Signal(11)));
    assert!(s.failures.iter().any(|(n, _, r)| n == "abrt" && *r == FailureReason::Signal(6)));
    assert!(text.contains("SIGSEGV") && text.contains("SIGABRT"));
}

#[test]
fn zz_p2_failed_text_exit0_is_ok_like_cargo() {
    let f = Fixture::new("zz-p2");
    let b = script(&f, "bin/liar", "echo 'test result: FAILED. 0 passed; 1 failed'\nexit 0\n");
    let (s, text) = run(vec![spec("liar", b)], None);
    eprintln!("P2 ok={} {text}", s.ok);
}

#[test]
fn zz_p3_spawn_failures_fail() {
    let f = Fixture::new("zz-p3");
    let missing = f.path("bin/missing");
    f.write("bin/noexec", "#!/bin/sh\nexit 0\n");
    let noexec = f.path("bin/noexec");
    std::fs::set_permissions(&noexec, std::fs::Permissions::from_mode(0o644)).unwrap();
    // ETXTBSY: a file still open for writing.
    let busy = f.path("bin/busy");
    let mut w = std::fs::File::create(&busy).unwrap();
    w.write_all(b"#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&busy, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (s, text) =
        run(vec![spec("missing", missing), spec("noexec", noexec), spec("busy", busy)], None);
    drop(w);
    eprintln!("{text}");
    assert!(!s.ok);
    assert_eq!(s.failures.len(), 3, "{:?}", s.failures);
    for (n, _, r) in &s.failures {
        assert!(matches!(r, FailureReason::Spawn(_)), "{n}: {r:?}");
    }
}

#[test]
fn zz_p4_capped_run_kill_and_segv_fail() {
    let f = Fixture::new("zz-p4");
    let hog = script(
        &f,
        "bin/hog",
        "exec python3 -c 'import time; x = bytearray(400 * 1024 * 1024); time.sleep(10)'\n",
    );
    let segv = script(&f, "bin/segv", "kill -SEGV $$\n");
    let runner = vec![OsString::from("/Volumes/AgentWork/slip-helper/scripts/capped-run.sh")];
    let mut h = spec("hog", hog);
    h.env.push(("SLIP_TEST_RSS_CAP_KB".into(), "65536".into()));
    let mut g = spec("segv", segv);
    g.env.push(("SLIP_TEST_RSS_CAP_KB".into(), "65536".into()));
    let (s, text) = run(vec![h, g], Some(&runner));
    eprintln!("{text}");
    assert!(!s.ok);
    assert_eq!(s.failures.len(), 2, "{:?}", s.failures);
    assert!(text.contains("capped-run: hog"), "{text}");
}

fn mkfifo(f: &Fixture, n: usize) -> (PathBuf, std::fs::File) {
    let fifo = f.path("jobserver.fifo");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut hold = OpenOptions::new().read(true).write(true).open(&fifo).unwrap();
    hold.write_all(&vec![b'+'; n]).unwrap();
    (fifo, hold)
}

#[test]
fn zz_p5_zero_token_fifo_completes() {
    let f = Fixture::new("zz-p5");
    let (fifo, _hold) = mkfifo(&f, 0);
    let b = script(&f, "bin/ok", "sleep 0.1\n");
    let pool = Pool::from_fifo(&fifo).unwrap();
    let specs: Vec<_> = (0..3).map(|i| spec(&format!("ok{i}"), b.clone())).collect();
    let mut out = Vec::new();
    let s = test_runner::run_binaries(specs, &pool, 4, None, &mut out);
    assert!(s.ok);
    assert_eq!(s.binaries_run, 3);
    assert_eq!(jobserver::status(&fifo).unwrap(), 0);
}

#[test]
fn zz_p6_missing_fifo_falls_back() {
    let (pool, cap) = test_runner::resolve_pool(Some("--jobserver-auth=fifo:/nonexistent/zz.fifo"));
    eprintln!(
        "P6 missing fifo: free={} cap={cap} default_parallelism={} cores={}",
        pool.is_free(),
        test_runner::default_parallelism(),
        jobserver::available_cores()
    );
}

#[test]
fn zz_p7_sixteen_token_fifo_concurrency() {
    let f = Fixture::new("zz-p7");
    let (fifo, _hold) = mkfifo(&f, 16);
    let active = f.path("active");
    let peaks = f.path("peaks");
    std::fs::create_dir_all(&active).unwrap();
    std::fs::create_dir_all(&peaks).unwrap();
    let probe = script(
        &f,
        "bin/probe",
        &format!(
            "id=\"$1\"\n: > \"{a}/$id\"\nsleep 1\nn=$(ls -1 \"{a}\" | wc -l)\necho $n > \"{p}/$id\"\nsleep 0.5\nrm -f \"{a}/$id\"\n",
            a = active.display(),
            p = peaks.display()
        ),
    );
    let (pool, cap) =
        test_runner::resolve_pool(Some(&format!("--jobserver-auth=fifo:{}", fifo.display())));
    let specs: Vec<_> = (0..30)
        .map(|i| {
            let mut s = spec(&format!("p{i}"), probe.clone());
            s.args = vec![OsString::from(format!("p{i}"))];
            s
        })
        .collect();
    let mut out = Vec::new();
    let s = test_runner::run_binaries(specs, &pool, cap, None, &mut out);
    assert!(s.ok);
    let max: usize = (0..30)
        .map(|i| std::fs::read_to_string(peaks.join(format!("p{i}"))).unwrap().trim().parse().unwrap())
        .max()
        .unwrap();
    eprintln!("P7 cap={cap} max concurrent binaries with a 16-token fifo = {max}");
    assert_eq!(jobserver::status(&fifo).unwrap(), 16);
}

/// Run alone, with ZZ_FIFO naming a private fifo holding 4 tokens (kept open
/// by the caller). The last binary sends SIGTERM to this process.
#[test]
#[ignore]
fn zz_p8_leak_child() {
    let fifo = PathBuf::from(std::env::var_os("ZZ_FIFO").unwrap());
    let f = Fixture::new("zz-p8");
    let sleeper = script(&f, "bin/sleeper", "sleep 3\n");
    let killer = script(&f, "bin/killer", "sleep 0.7\nkill -TERM $PPID\nsleep 3\n");
    let pool = Pool::from_fifo(&fifo).unwrap();
    let mut specs: Vec<_> = (0..3).map(|i| spec(&format!("s{i}"), sleeper.clone())).collect();
    specs.push(spec("killer", killer));
    let mut out = Vec::new();
    let _ = test_runner::run_binaries(specs, &pool, 8, None, &mut out);
}

#[test]
fn zz_p9_parse_real_streams() {
    for s in ["kiln", "test"] {
        let p = format!("/Volumes/AgentWork/slip-helper/.build/review-206/zz_head_{s}.jsonl");
        let text = std::fs::read_to_string(&p).unwrap();
        let parsed = test_runner::parse_cargo_messages(&text);
        let mut lines: Vec<String> = parsed
            .tests
            .iter()
            .map(|t| format!("{}\t{}", t.src_path.as_ref().unwrap().display(), t.executable.display()))
            .collect();
        lines.sort();
        std::fs::write(format!("{p}.xtask"), lines.join("\n") + "\n").unwrap();
        eprintln!("P9 {s}: {} test artifacts, {} bin exes, {} out_dirs", parsed.tests.len(), parsed.bin_exes.len(), parsed.out_dirs.len());
    }
}

#[test]
fn zz_p10_orphan_holding_pipe_delays_completion() {
    let f = Fixture::new("zz-p10");
    let b = script(&f, "bin/orphan", "sleep 6 &\necho parent-done\nexit 0\n");
    let t = std::time::Instant::now();
    let (s, _text) = run(vec![spec("orphan", b)], None);
    eprintln!("P10 ok={} binary exited at once, run_binaries returned after {:.1}s", s.ok, t.elapsed().as_secs_f64());
}
