//! Probe: each slot that comes starts the wait again (`spec/exec.md` §3).
use std::io::Write as _;
use std::os::fd::AsRawFd as _;
use std::time::Duration;

use slip_exec::jobserver::Pool;

use super::with_threads_within;

#[test]
fn zz_each_slot_that_comes_starts_the_wait_again() {
    let (read, write) = std::io::pipe().unwrap();
    let flags = format!("--jobserver-auth=fifo:/proc/self/fd/{}", read.as_raw_fd());
    let pool = Pool::from_makeflags(&flags).with_jobs(4);
    let threads = std::thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..3 {
                std::thread::sleep(Duration::from_millis(2000));
                (&write).write_all(b"+").unwrap();
            }
        });
        with_threads_within(&pool, Duration::from_secs(5), |n| n)
    });
    assert_eq!(threads, 4);
}
