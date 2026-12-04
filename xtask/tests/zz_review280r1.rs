//! Review 280 r1 probes: the forked-writer window for the two entry points
//! the permanent `wp280_forked_writer_window` does not exercise:
//! `write_new_executable` (the hard-link branch) and `copy_executable`.
//! Same forcing as the permanent test: threads spin fork+exec through
//! `CommandExt::uid`, which makes std fork instead of `posix_spawn`.

#![cfg(target_os = "linux")]

mod common;

use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt as _;
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

const WORKERS: usize = 4;
const FORKERS: usize = 4;
const ROUNDS: usize = 150;

fn run(path: &Path, marker: &str) -> usize {
    match Command::new(path).output() {
        Ok(output) => {
            assert!(output.status.success(), "{}: {output:?}", path.display());
            assert_eq!(output.stdout, format!("{marker}\n").as_bytes());
            0
        }
        Err(err) if err.kind() == ErrorKind::ExecutableFileBusy => 1,
        Err(err) => panic!("{}: {err}", path.display()),
    }
}

fn under_forks(work: impl Fn(usize, usize) -> usize + Sync) -> (usize, usize) {
    // The process's own uid (Linux): /proc/self is owned by the euid.
    let uid = std::fs::metadata("/proc/self").unwrap().uid();
    let ready = Barrier::new(FORKERS + 1);
    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        let forkers: Vec<_> = (0..FORKERS)
            .map(|_| {
                scope.spawn(|| {
                    let mut command = Command::new("/bin/true");
                    command.uid(uid).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                    let first = command.status();
                    ready.wait();
                    assert!(first.unwrap().success());
                    let mut forks = 1;
                    while !stop.load(Ordering::Relaxed) {
                        assert!(command.status().unwrap().success());
                        forks += 1;
                    }
                    forks
                })
            })
            .collect();
        ready.wait();
        let work = &work;
        let workers: Vec<_> = (0..WORKERS)
            .map(|w| scope.spawn(move || (0..ROUNDS).map(|r| work(w, r)).sum::<usize>()))
            .collect();
        let results: Vec<_> = workers.into_iter().map(thread::ScopedJoinHandle::join).collect();
        stop.store(true, Ordering::Relaxed);
        let forks: usize = forkers.into_iter().map(|t| t.join().unwrap()).sum();
        (forks, results.into_iter().map(Result::unwrap).sum())
    })
}

#[test]
fn zz_review280r1_write_new_executable_under_fork() {
    let f = common::Fixture::empty("zz-review280r1-new");
    let (forks, busy) = under_forks(|w, r| {
        let p = f.path(&format!("bin/w{w}/n{r}"));
        common::write_new_executable(&p, format!("#!/bin/sh\necho new {w} {r}\n")).unwrap();
        run(&p, &format!("new {w} {r}"))
    });
    eprintln!("zz_review280r1 new: {forks} forks, {busy} ETXTBSY");
    assert_eq!(busy, 0, "ETXTBSY under concurrent fork (write_new_executable)");
}

#[test]
fn zz_review280r1_copy_executable_under_fork() {
    let f = common::Fixture::empty("zz-review280r1-copy");
    let sources: Vec<_> = (0..WORKERS)
        .map(|w| {
            let s = f.path(&format!("src/s{w}"));
            common::write_executable(&s, format!("#!/bin/sh\necho copy {w}\n")).unwrap();
            s
        })
        .collect();
    let (forks, busy) = under_forks(|w, r| {
        let p = f.path(&format!("bin/w{w}/c{r}"));
        common::copy_executable(&sources[w], &p).unwrap();
        run(&p, &format!("copy {w}"))
    });
    eprintln!("zz_review280r1 copy: {forks} forks, {busy} ETXTBSY");
    assert_eq!(busy, 0, "ETXTBSY under concurrent fork (copy_executable)");
}
