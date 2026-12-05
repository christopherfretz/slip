// WP-281 FR2 re-check 2 probes (not for merge).

/// SF-2, the "fresh jobs with inconsistent timestamps carry a null wait"
/// clause of §2.1: a fresh row (first step after the attempt start) whose
/// first step precedes its own creation must not derive a negative wait.
/// Also: skipped, unstarted, attempt-3 reuse from attempt 1 and 2.
#[test]
fn zz281r2_runner_timing_rows_never_derive_a_negative_or_reused_wait() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../.github/scripts/runner-timing.py");
    let driver = r#"
import datetime, importlib.util, json, sys
spec = importlib.util.spec_from_file_location("rt", sys.argv[1])
rt = importlib.util.module_from_spec(spec); spec.loader.exec_module(rt)
start = datetime.datetime.fromisoformat("2026-12-05T03:00:00Z")
def job(created, steps): return {"id": 1, "name": "x", "created_at": created, "steps": steps, "completed_at": None}
rows = [
  job("2026-12-05T03:00:05Z", [{"number": 1, "started_at": "2026-12-05T03:00:02Z"}]),
  job("2026-12-05T03:00:05Z", []),
  job("2026-12-05T03:00:05Z", [{"number": 1, "started_at": None}]),
  job("2026-12-05T03:00:05Z", [{"number": 1, "started_at": "2026-12-05T01:00:00Z"}]),
  job("2026-12-05T03:00:05Z", [{"number": 1, "started_at": "2026-12-05T02:30:00Z"}]),
  job("2026-12-05T03:00:05Z", [{"number": 1, "started_at": "2026-12-05T03:00:09Z"}]),
]
print(json.dumps([[r["reused"], r["queue_wait_seconds"]] for r in (rt.job_timing(j, "check", start) for j in rows)]))
"#;
    let out = Command::new("python3")
        .args(["-I", "-B", "-c", driver])
        .arg(&script)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "[[false, null], [false, null], [false, null], [true, null], [true, null], [false, 4.0]]"
    );
}
