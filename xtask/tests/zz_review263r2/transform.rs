//! Review 263 re-check 2 probes (zz, not permanent).
use super::{
    FallbackTokenCleanup, GroupCleanup, GroupWatchdog, end_and_signal, next_cleanup_token,
    spawn_sleep_leader, wait_sleep_running,
};
use crate::common::Fixture;

fn starttime(pid: &str) -> Option<String> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    Some(stat.rsplit_once(") ")?.1.split_ascii_whitespace().nth(19)?.to_owned())
}

/// Q3 (PID reuse, starttime): the pgid/pid files name a live process that is a
/// different instance from the one the test recorded (a recycled PID, here an
/// unrelated `sleep` leading its own group, with no token). Every transform-side
/// guard, the watchdog included, must spare it: same starttime, ended by our SIGTERM.
#[test]
fn zz_review263r2_recycled_pid_is_spared_by_every_transform_guard() {
    let f = Fixture::empty("zz-263r2-recycled");
    let other = spawn_sleep_leader("300");
    let pid = other.id().to_string();
    wait_sleep_running(&pid);
    let before = starttime(&pid);
    let file = f.path("ids.txt");
    std::fs::write(&file, &pid).unwrap();
    let token = next_cleanup_token("zz-recycled");
    drop(GroupCleanup::group(file.clone(), Some(file.clone()), &token));
    drop(GroupCleanup::grandchild_with_token(file.clone(), &token));
    drop(GroupCleanup::grandchild_in_dir(file.clone(), f.path(""), b"sleep\0"));
    drop(FallbackTokenCleanup::new(&token));
    let wd = GroupWatchdog::start(file.clone(), &token, std::time::Duration::from_millis(10));
    std::thread::sleep(std::time::Duration::from_millis(300));
    drop(wd);
    let after = starttime(&pid);
    let sig = end_and_signal(other);
    assert_eq!(before, after, "starttime changed for {pid}");
    assert_eq!(sig, Some(15), "a transform guard signalled recycled pid {pid}");
}
