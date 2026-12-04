//! Fixture publication while sibling threads fork in the test process.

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

/// Runs a published fixture. Returns 1 for a busy exec attempt, 0 for a run
/// with the expected output. Other spawn or output failures fail at the path.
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

fn script(marker: &str) -> String {
    format!("#!/bin/sh\necho {marker}\n")
}

/// Busy exec attempts per entry point of the publication helper.
#[derive(Default)]
struct Busy {
    write: usize,
    write_new: usize,
    copy: usize,
}

#[test]
fn wp280_forked_writer_window() {
    let fixture = common::Fixture::empty("wp280-fork");
    // The process's own uid: /proc/self is owned by the euid (review 280 r1
    // N-2: the fixture root may sit on a mount with remapped ownership).
    let uid = std::fs::metadata("/proc/self").unwrap().uid();
    // One source per worker for `copy_executable`, published before any fork.
    let sources: Vec<_> = (0..WORKERS)
        .map(|worker| {
            let source = fixture.path(&format!("src/s{worker}"));
            common::write_executable(&source, script(&format!("copy {worker}"))).unwrap();
            source
        })
        .collect();
    let ready = Barrier::new(FORKERS + 1);
    let stop = AtomicBool::new(false);

    let (forks, busy) = thread::scope(|scope| {
        let forkers: Vec<_> = (0..FORKERS)
            .map(|_| {
                scope.spawn(|| {
                    // Setting the uid forces Rust to fork before exec. A
                    // concurrent writer in this test process can leak into
                    // that child until it reaches exec.
                    let mut command = Command::new("/bin/true");
                    command
                        .uid(uid)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null());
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

        let workers: Vec<_> = (0..WORKERS)
            .map(|worker| {
                let fixture = &fixture;
                let source = &sources[worker];
                scope.spawn(move || {
                    // Every entry point of the helper publishes inside the
                    // same fork window (review 280 r1 SF-1: the hard-link
                    // branch and the copy were not exercised).
                    let mut busy = Busy::default();
                    for round in 0..ROUNDS {
                        let path = fixture.path(&format!("bin/w{worker}/s{round}"));
                        let marker = format!("{worker} {round}");
                        common::write_executable(&path, script(&marker)).unwrap();
                        busy.write += run(&path, &marker);
                        let marker = format!("again {worker} {round}");
                        common::write_executable(&path, script(&marker)).unwrap();
                        busy.write += run(&path, &marker);

                        let path = fixture.path(&format!("bin/w{worker}/n{round}"));
                        let marker = format!("new {worker} {round}");
                        common::write_new_executable(&path, script(&marker)).unwrap();
                        busy.write_new += run(&path, &marker);

                        let path = fixture.path(&format!("bin/w{worker}/c{round}"));
                        common::copy_executable(source, &path).unwrap();
                        busy.copy += run(&path, &format!("copy {worker}"));
                    }
                    busy
                })
            })
            .collect();
        let results: Vec<_> = workers.into_iter().map(thread::ScopedJoinHandle::join).collect();
        stop.store(true, Ordering::Relaxed);
        let forks: usize = forkers.into_iter().map(|thread| thread.join().unwrap()).sum();
        let mut busy = Busy::default();
        for result in results {
            let one = result.unwrap();
            busy.write += one.write;
            busy.write_new += one.write_new;
            busy.copy += one.copy;
        }
        (forks, busy)
    });
    eprintln!(
        "{} publishes and execs, {forks} forks, ETXTBSY: write_executable {}, \
         write_new_executable {}, copy_executable {}",
        WORKERS * ROUNDS * 4,
        busy.write,
        busy.write_new,
        busy.copy
    );
    assert_eq!(busy.write, 0, "ETXTBSY under concurrent fork (write_executable)");
    assert_eq!(busy.write_new, 0, "ETXTBSY under concurrent fork (write_new_executable)");
    assert_eq!(busy.copy, 0, "ETXTBSY under concurrent fork (copy_executable)");
}
