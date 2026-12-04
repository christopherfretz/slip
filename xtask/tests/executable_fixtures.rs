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

/// Returns the number of busy exec attempts. Other spawn or output failures
/// fail at the attempted path.
fn publish_and_run(path: &Path, marker: &str) -> usize {
    common::write_executable(path, format!("#!/bin/sh\necho {marker}\n")).unwrap();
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

#[test]
fn wp280_forked_writer_window() {
    let fixture = common::Fixture::empty("wp280-fork");
    let uid = std::fs::metadata(fixture.root()).unwrap().uid();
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
                scope.spawn(move || {
                    let mut busy = 0;
                    for round in 0..ROUNDS {
                        let path = fixture.path(&format!("bin/w{worker}/s{round}"));
                        busy += publish_and_run(&path, &format!("{worker} {round}"));
                        busy += publish_and_run(&path, &format!("again {worker} {round}"));
                    }
                    busy
                })
            })
            .collect();
        let results: Vec<_> = workers.into_iter().map(thread::ScopedJoinHandle::join).collect();
        stop.store(true, Ordering::Relaxed);
        let forks: usize = forkers.into_iter().map(|thread| thread.join().unwrap()).sum();
        let busy: usize = results.into_iter().map(Result::unwrap).sum();
        (forks, busy)
    });
    eprintln!("{} publishes and execs, {forks} forks, {busy} ETXTBSY", WORKERS * ROUNDS * 2);
    assert_eq!(busy, 0, "ETXTBSY under concurrent fork");
}
