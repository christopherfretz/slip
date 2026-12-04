//! Review 280 probes: the real fork-inheritance window, forced by threads
//! that spin `fork`+`exec` (via `CommandExt::uid`, which makes std use
//! `fork` instead of `posix_spawn`) while workers publish and exec fixtures.
//! A writer descriptor opened in THIS process during publication is
//! inherited by a forked child until it execs; an exec of the published
//! inode in that window fails with `ETXTBSY`.

mod common;

use common::Fixture;
use std::os::unix::fs::MetadataExt as _;
use std::os::unix::process::CommandExt as _;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

const WORKERS: usize = 4;
const FORKERS: usize = 4;
const ROUNDS: usize = 150;

#[test]
fn zz_review280_forked_writer_window() {
    let f = Fixture::empty("zz-review280-fork");
    let uid = std::fs::metadata(f.root()).unwrap().uid();
    let stop = Arc::new(AtomicBool::new(false));
    let forks = Arc::new(AtomicUsize::new(0));
    let forkers: Vec<_> = (0..FORKERS)
        .map(|_| {
            let stop = Arc::clone(&stop);
            let forks = Arc::clone(&forks);
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let _ = Command::new("/bin/true")
                        .uid(uid)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                    forks.fetch_add(1, Ordering::Relaxed);
                }
            })
        })
        .collect();
    let busy = Arc::new(AtomicUsize::new(0));
    let start = Instant::now();
    std::thread::scope(|s| {
        for w in 0..WORKERS {
            let busy = Arc::clone(&busy);
            let f = &f;
            s.spawn(move || {
                for r in 0..ROUNDS {
                    let p = f.path(&format!("bin/w{w}/s{r}"));
                    common::write_executable(&p, format!("#!/bin/sh\necho {w} {r}\n")).unwrap();
                    match Command::new(&p).output() {
                        Ok(o) => {
                            assert!(o.status.success(), "{o:?}");
                            assert_eq!(o.stdout, format!("{w} {r}\n").as_bytes());
                        }
                        Err(e) if e.raw_os_error() == Some(26) => {
                            busy.fetch_add(1, Ordering::Relaxed);
                        }
                        Err(e) => panic!("{}: {e}", p.display()),
                    }
                    // A rewrite in place of an existing fixture, the s9_5 shape.
                    common::write_executable(&p, format!("#!/bin/sh\necho again {w} {r}\n"))
                        .unwrap();
                    match Command::new(&p).output() {
                        Ok(o) => assert_eq!(o.stdout, format!("again {w} {r}\n").as_bytes()),
                        Err(e) if e.raw_os_error() == Some(26) => {
                            busy.fetch_add(1, Ordering::Relaxed);
                        }
                        Err(e) => panic!("{}: {e}", p.display()),
                    }
                }
            });
        }
    });
    let elapsed = start.elapsed();
    stop.store(true, Ordering::Relaxed);
    for t in forkers {
        t.join().unwrap();
    }
    let busy = busy.load(Ordering::Relaxed);
    eprintln!(
        "zz_review280: {} publishes+execs, {} forks, {busy} ETXTBSY, {:?} ({:?} per publish+exec)",
        WORKERS * ROUNDS * 2,
        forks.load(Ordering::Relaxed),
        elapsed,
        elapsed / u32::try_from(WORKERS * ROUNDS * 2).unwrap()
    );
    assert_eq!(busy, 0, "ETXTBSY under concurrent fork");
}

/// Per-call cost of the helper alone, single-threaded, no forkers.
#[test]
fn zz_review280_helper_cost() {
    let f = Fixture::empty("zz-review280-cost");
    let n = 200u32;
    let start = Instant::now();
    for i in 0..n {
        common::write_executable(&f.path(&format!("bin/c{i}")), "#!/bin/sh\nexit 0\n").unwrap();
    }
    let helper = start.elapsed() / n;
    let start = Instant::now();
    for i in 0..n {
        std::fs::write(f.path(&format!("bin/d{i}")), "#!/bin/sh\nexit 0\n").unwrap();
    }
    let plain = start.elapsed() / n;
    eprintln!("zz_review280: helper {helper:?}/call, plain fs::write {plain:?}/call");
}
