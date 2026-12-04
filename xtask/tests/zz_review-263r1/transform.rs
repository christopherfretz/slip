//! Review probes for WP-263 FR1 (re-check r1). Child module of `transform.rs`
//! so the private cleanup guards are reachable through `super::`.

use super::{GroupCleanup, proc_is_dead};
use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::process::{Command, Stdio};

/// Ends `child` with SIGTERM (if still alive) and returns the signal it died
/// of: 9 means something else SIGKILLed it first, 15 means it was alive.
fn end_and_signal(mut child: std::process::Child) -> Option<i32> {
    if matches!(child.try_wait(), Ok(None)) {
        let _ = Command::new("kill").args(["-TERM", &child.id().to_string()]).status();
    }
    child.wait().unwrap().signal()
}

fn spawn_leader(arg: &str) -> std::process::Child {
    let mut c = Command::new("sleep");
    c.arg(arg).process_group(0).stdin(Stdio::null());
    c.spawn().unwrap()
}

fn wait_running(pid: &str) {
    let dl = std::time::Instant::now() + std::time::Duration::from_mins(1);
    while !std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|b| b.starts_with(b"sleep\0")) {
        assert!(std::time::Instant::now() < dl, "{pid} never exec'd sleep");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Q3: the pgid file names a process that is NOT part of the guarded run (the
/// shape of a recycled PID: a live group leader). `GroupCleanup::group`'s
/// N-1 check (alive, `pgrp == pid`) cannot tell it from the original.
#[test]
fn zz_review263r1_group_cleanup_spares_an_unrelated_group_leader() {
    let f = crate::common::Fixture::empty("zz-r263r1-recycled-leader");
    let pgid_file = f.path("pgid.txt");
    let other = spawn_leader("300");
    let other_pid = other.id().to_string();
    wait_running(&other_pid);
    std::fs::write(&pgid_file, &other_pid).unwrap();
    drop(GroupCleanup::group(pgid_file, None));
    let sig = end_and_signal(other);
    assert_eq!(sig, Some(15), "GroupCleanup::group SIGKILLed unrelated group leader {other_pid}");
}

/// Q3: the same for `grandchild_only`: an unrelated `sleep 120` (the needle is
/// a command line, not a per-test marker) is signalled.
#[test]
fn zz_review263r1_grandchild_only_spares_an_unrelated_sleep_120() {
    let f = crate::common::Fixture::empty("zz-r263r1-recycled-gc");
    let pid_file = f.path("pid.txt");
    let other = spawn_leader("120");
    let other_pid = other.id().to_string();
    wait_running(&other_pid);
    std::fs::write(&pid_file, &other_pid).unwrap();
    drop(GroupCleanup::grandchild_only(pid_file, b"sleep\x00120\0"));
    let sig = end_and_signal(other);
    assert_eq!(sig, Some(15), "grandchild_only SIGKILLed unrelated `sleep 120` {other_pid}");
}

/// Q5: at `10017db8b` `GroupCleanup` sent `kill -KILL -- -<pg>` whenever the
/// pgid file was non-empty, which also took group members after the leader
/// was reaped. FR1 skips the group kill once the leader is gone, so a member
/// not named in `pid_file` survives.
#[test]
fn zz_review263r1_group_cleanup_kills_members_after_leader_is_reaped() {
    let f = crate::common::Fixture::empty("zz-r263r1-leaderless");
    let pgid_file = f.path("pgid.txt");
    // Leader: waits on stdin so the member can join its group first.
    let mut leader = Command::new("sh");
    leader.args(["-c", "read -r _"]).process_group(0).stdin(Stdio::piped());
    let mut leader = leader.spawn().unwrap();
    let pg = leader.id();
    let mut member = Command::new("sleep");
    member.arg("300").process_group(i32::try_from(pg).unwrap()).stdin(Stdio::null());
    let member = member.spawn().unwrap();
    let member_pid = member.id().to_string();
    wait_running(&member_pid);
    drop(leader.stdin.take());
    leader.wait().unwrap();
    assert!(proc_is_dead(&pg.to_string()));
    std::fs::write(&pgid_file, pg.to_string()).unwrap();
    drop(GroupCleanup::group(pgid_file, None));
    let sig = end_and_signal(member);
    assert_eq!(sig, Some(9), "GroupCleanup left group {pg} member {member_pid} alive (leader reaped)");
}
