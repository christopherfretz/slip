//! Re-check b of WP-235 FR1 (probe): `migrate_driver.rs` sums
//! `/proc/thread-self/stat` of the coordinator and of each worker thread it
//! spawns around `parse_observer_with`. But the parse and the callback `f`
//! (digest, extract, plan) run on Kiln's own `kiln-front-end` thread
//! (`FrontEndOptions::own_thread` defaults to true), which exits before the
//! worker reads its ticks. So the worker's delta misses nearly all the work.
//! This probe shows the callback runs on another thread, and that CPU burnt
//! inside the callback is not in the calling thread's `thread-self` delta.

mod common;

use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};

fn thread_ticks() -> u64 {
    let text = std::fs::read_to_string("/proc/thread-self/stat").unwrap();
    let rest = text.rsplit_once(')').unwrap().1;
    let mut f = rest.split_whitespace().skip(11);
    let u: u64 = f.next().unwrap().parse().unwrap();
    let s: u64 = f.next().unwrap().parse().unwrap();
    u + s
}

#[test]
fn zz_review_235b_callback_cpu_is_not_in_the_callers_thread_self() {
    let base = common::work_root().join(format!("zz-review-235b-thread-{}", std::process::id()));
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
    let caller = std::thread::current().id();
    let t0 = thread_ticks();
    let (_, seen) = parse_observer_with(&o, Phase::Map, 0, ParseOptions::default(), |_unit| {
        let inner = std::thread::current();
        let c0 = thread_ticks();
        // Burn ~0.5 s of on-CPU time inside the callback (deterministic work).
        let mut x: u64 = 1;
        while thread_ticks() < c0 + 50 {
            for i in 0..100_000u64 {
                x = std::hint::black_box(x.wrapping_mul(6364136223846793005).wrapping_add(i));
            }
        }
        (inner.id(), inner.name().map(str::to_owned), thread_ticks() - c0)
    })
    .unwrap();
    let dt = thread_ticks() - t0;
    let (inner_id, inner_name, inner_ticks) = seen.unwrap();
    eprintln!(
        "callback thread {inner_name:?} (same as caller: {}), callback ticks {inner_ticks}, \
         caller thread-self delta {dt}",
        inner_id == caller
    );
    let _ = std::fs::remove_dir_all(&base);
    // The defect: the caller's thread-self delta does not include the callback's CPU.
    assert!(
        inner_id == caller && dt >= inner_ticks,
        "callback ran on {inner_name:?}, not the caller; its {inner_ticks} ticks are missing \
         from the caller's thread-self delta ({dt})"
    );
}
