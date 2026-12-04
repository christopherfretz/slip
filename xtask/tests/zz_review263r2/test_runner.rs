//! Review 263 re-check 2 probes (zz, not permanent).
use super::{FallbackMarkerCleanup, HeartbeatCleanup, pid_alive_with_marker};
use crate::common::Fixture;
use std::os::unix::process::ExitStatusExt as _;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn spawn_marked_reader(marker: &str) -> std::process::Child {
    use std::os::unix::process::CommandExt as _;
    let mut c = Command::new("sh");
    c.args(["-c", "read -r _", marker])
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = c.spawn().unwrap();
    let pid = child.id();
    let dl = Instant::now() + Duration::from_mins(1);
    while !pid_alive_with_marker(pid, marker) {
        assert!(Instant::now() < dl, "marked reader {pid} never exec'd");
        std::thread::sleep(Duration::from_millis(5));
    }
    child
}

/// Ends the reader cleanly; returns the signal it died of (None = exited, i.e. spared).
fn end_reader(mut child: std::process::Child) -> Option<i32> {
    drop(child.stdin.take());
    child.wait().unwrap().signal()
}

/// Q3 (wrong process): another xtask test binary whose pid is our pid with one
/// more digit runs the same test, so its process carries `sf4-hb-hb-unwind-<ourpid>7`.
/// `FallbackMarkerCleanup` scans every process with a substring match and so
/// SIGKILLs it (and its group) on drop, on the PASSING path too.
#[test]
fn zz_review263r2_fallback_marker_spares_a_foreign_marker_with_our_pid_as_prefix() {
    let own = std::process::id();
    let ours = format!("sf4-hb-hb-unwind-{own}");
    let foreign = format!("sf4-hb-hb-unwind-{own}7");
    let other = spawn_marked_reader(&foreign);
    let other_pid = other.id();
    drop(FallbackMarkerCleanup { gate: None, marker: ours });
    let sig = end_reader(other);
    assert_eq!(sig, None, "FallbackMarkerCleanup killed foreign process {other_pid} (signal {sig:?})");
}

/// Q3 (recycled PID + same shape): the pid file names a live process that is not
/// ours but whose marker extends ours (the pid was recycled by the other binary's
/// run of the same test). Starttime is checked so the survivor is the same instance.
#[test]
fn zz_review263r2_heartbeat_cleanup_spares_a_recycled_pid_with_a_foreign_marker() {
    let f = Fixture::new("zz-263r2-hb-recycled");
    let own = std::process::id();
    let foreign = format!("sf4-hb-hb-unwind-{own}3");
    let other = spawn_marked_reader(&foreign);
    let other_pid = other.id();
    let start = |p: u32| {
        std::fs::read_to_string(format!("/proc/{p}/stat"))
            .ok()
            .and_then(|s| s.rsplit_once(") ").map(|(_, r)| r.split_ascii_whitespace().nth(19).unwrap_or("").to_owned()))
    };
    let before = start(other_pid);
    let pid_file = f.path("hb.pid");
    std::fs::write(&pid_file, other_pid.to_string()).unwrap();
    drop(HeartbeatCleanup {
        pid_file: pid_file.clone(),
        marker: format!("sf4-hb-hb-unwind-{own}"),
        worker: None,
    });
    let after = start(other_pid);
    let sig = end_reader(other);
    assert_eq!(before, after, "starttime changed");
    assert_eq!(sig, None, "HeartbeatCleanup killed recycled foreign pid {other_pid} (signal {sig:?})");
}
