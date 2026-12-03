//! Re-check c of WP-235 FR2 (probe, built on re-check b's): `migrate_driver.rs` sums
//! `/proc/thread-self/stat` of the coordinator and of each worker thread it
//! spawns around `parse_observer_with`. But the parse and the callback `f`
//! (digest, extract, plan) run on Kiln's own `kiln-front-end` thread
//! (`FrontEndOptions::own_thread` defaults to true), which exits before the
//! worker reads its ticks. So the worker's delta misses nearly all the work.
//! Z6 (MF-1's reading as a delta from the callback's start) is killable
//! without Kiln: `before_collect` (slip_kiln's own hook, made public here)
//! runs on the front-end thread before the callback, so CPU burnt there is in
//! the absolute reading at the callback's end and not in Z6's delta.

mod common;

use slip_kiln::{ParseOptions, parse_observer_hooked};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};

fn thread_ticks() -> u64 {
    let text = std::fs::read_to_string("/proc/thread-self/stat").unwrap();
    let rest = text.rsplit_once(')').unwrap().1;
    let mut f = rest.split_whitespace().skip(11);
    let u: u64 = f.next().unwrap().parse().unwrap();
    let s: u64 = f.next().unwrap().parse().unwrap();
    u + s
}

fn burn(ticks: u64) {
    let c0 = thread_ticks();
    let mut x: u64 = 1;
    while thread_ticks() < c0 + ticks {
        for i in 0..100_000u64 {
            x = std::hint::black_box(x.wrapping_mul(6364136223846793005).wrapping_add(i));
        }
    }
}

#[test]
fn zz_review_235c_pre_callback_cpu_kills_z6() {
    const PRE: u64 = 30;
    let base = common::work_root().join(format!("zz-review-235c-z6-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let base = std::fs::canonicalize(&base).unwrap();
    std::fs::write(base.join("main.cpp"), "int x = 1;\n").unwrap();
    let o = Observer {
        id: Digest([7; 32]),
        command: Command {
            directory: base.to_str().unwrap().as_bytes().to_vec(),
            argv: vec![b"c++".to_vec(), b"-fsyntax-only".to_vec(), b"main.cpp".to_vec()],
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let (_, seen) = parse_observer_hooked(
        &o,
        Phase::Map,
        0,
        ParseOptions::default(),
        |_unit| {
            let start = thread_ticks();
            let end = thread_ticks();
            (start, end)
        },
        |_fe| burn(PRE),
    )
    .unwrap();
    let (start, end) = seen.unwrap();
    let z6 = end - start;
    eprintln!("Z6PROBE absolute at callback end {end}, Z6 delta {z6}, pre-callback burn {PRE}");
    let _ = std::fs::remove_dir_all(&base);
    assert!(end >= PRE, "the absolute reading must hold the pre-callback burn");
    assert!(z6 < PRE, "Z6's delta misses the pre-callback burn");
}
