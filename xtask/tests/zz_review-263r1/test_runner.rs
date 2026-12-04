//! Review probes for WP-263 FR1 (re-check r1). Child module of
//! `test_runner.rs` so the private cleanup guards are reachable via `super::`.

use super::{SignalProbeCleanup, pid_alive_with_marker, script, wait_child_bounded};
use std::os::unix::process::CommandExt as _;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn proc_dead(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| s.rsplit_once(") ").and_then(|(_, r)| r.chars().next()))
        .is_none_or(|c| matches!(c, 'Z' | 'X' | 'x'))
}

/// N-2 / Q4: `SignalProbeCleanup` must take the marked sleeper's whole group,
/// including its unmarked `sleep 300` child, not only the marked shell. The
/// permanent N-2 test only checks the marked shell, so a cleanup that drops
/// the group kill still passes it (and leaves `sleep 300` behind).
#[test]
fn zz_review263r1_signal_probe_cleanup_kills_the_sleepers_children() {
    let f = crate::common::Fixture::new("zz-r263r1-n2-inner");
    let pids_dir = f.path("pids");
    std::fs::create_dir_all(&pids_dir).unwrap();
    let marker = format!("slip-zz-r263r1-sleeper-{}", std::process::id());
    let sleeper = script(
        &f,
        "bin/sleeper",
        &format!(
            "exec sh -c 'echo $$ > \"{p}/s.pid\"; sleep 300 & echo $! > \"{p}/../inner\"; wait' \"{marker}\"\n",
            p = pids_dir.display(),
        ),
    );
    let mut cmd = Command::new(&sleeper);
    cmd.process_group(0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut handle = cmd.spawn().unwrap();
    let group = handle.id();
    let dl = Instant::now() + Duration::from_mins(1);
    let inner: u32 = loop {
        if let Ok(s) = std::fs::read_to_string(f.path("inner"))
            && let Ok(p) = s.trim().parse::<u32>()
            && std::fs::read(format!("/proc/{p}/cmdline")).is_ok_and(|b| b.starts_with(b"sleep\0"))
        {
            break p;
        }
        assert!(Instant::now() < dl, "sleeper never started");
        std::thread::sleep(Duration::from_millis(10));
    };
    let stub = Command::new("sh")
        .args(["-c", "trap '' TERM; read -r _"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let guard_pids = pids_dir.clone();
    let guard_marker = marker.clone();
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let mut guard =
            SignalProbeCleanup { pids_dir: guard_pids, marker: guard_marker, child: Some(stub) };
        let _ = wait_child_bounded(guard.child.as_mut().unwrap(), Duration::from_millis(100), "hung");
    }));
    assert!(unwound.is_err());
    let dl = Instant::now() + Duration::from_secs(10);
    while !proc_dead(inner) && Instant::now() < dl {
        std::thread::sleep(Duration::from_millis(10));
    }
    let survived = !proc_dead(inner);
    if survived {
        // Our own group (spawned above with process_group(0)): end it.
        let _ = Command::new("kill").args(["-9", "--", &format!("-{group}")]).status();
    }
    let _ = handle.wait();
    assert!(!pid_alive_with_marker(group, &marker));
    assert!(!survived, "SignalProbeCleanup left the sleeper's child `sleep 300` ({inner}) alive");
}
