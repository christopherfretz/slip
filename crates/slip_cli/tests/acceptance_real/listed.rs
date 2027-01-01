//! Runs a list of tests made at run time, with the command line and the output of libtest, which
//! the gate reads (`spec/harness.md` §2.1: `--list`, `--exact`, the summary line).

use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::Done;

/// Options of libtest that take a value.
const WITH_VALUE: [&str; 5] = ["--test-threads", "--skip", "--format", "--color", "--logfile"];

pub fn main<T: Sync>(
    tests: Vec<(String, T)>,
    run: impl Fn(&(String, T)) -> Result<Done, String> + Sync,
) -> ExitCode {
    let (mut filters, mut skips) = (Vec::new(), Vec::new());
    let (mut exact, mut list, mut ignored) = (false, false, false);
    let mut threads = std::env::var("RUST_TEST_THREADS").ok();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let (option, mut value) = match arg.split_once('=') {
            Some((option, value)) => (option.to_owned(), Some(value.to_owned())),
            None => (arg.clone(), None),
        };
        if value.is_none() && WITH_VALUE.contains(&option.as_str()) {
            value = args.next();
        }
        match option.as_str() {
            "--exact" => exact = true,
            "--list" => list = true,
            "--ignored" => ignored = true,
            "--skip" => skips.extend(value),
            "--test-threads" => threads = value,
            option if option.starts_with('-') => {}
            _ => filters.push(arg),
        }
    }
    let total = tests.len();
    let named = |filter: &String, name: &str| {
        if exact { name == filter } else { name.contains(filter.as_str()) }
    };
    // None is ignored, so `--ignored` runs none.
    let chosen: Vec<_> = tests
        .into_iter()
        .filter(|(name, _)| {
            !ignored
                && (filters.is_empty() || filters.iter().any(|filter| named(filter, name)))
                && !skips.iter().any(|skip| named(skip, name))
        })
        .collect();
    if list {
        for (name, _) in &chosen {
            println!("{name}: test");
        }
        println!("\n{} tests, 0 benchmarks", chosen.len());
        return ExitCode::SUCCESS;
    }
    let threads = threads.and_then(|n| n.parse().ok()).filter(|&n| n > 0).unwrap_or(1);
    run_all(&chosen, total, threads, &run)
}

fn run_all<T: Sync>(
    tests: &[(String, T)],
    total: usize,
    threads: usize,
    run: &(impl Fn(&(String, T)) -> Result<Done, String> + Sync),
) -> ExitCode {
    println!("\nrunning {} tests", tests.len());
    let next = AtomicUsize::new(0);
    let (failed, skipped) = (Mutex::new(Vec::new()), Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(test) = tests.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let name = &test.0;
                    let end = catch_unwind(AssertUnwindSafe(|| run(test)))
                        .unwrap_or_else(|_| Err("it panicked, see above".to_owned()));
                    // One call for a line, so that no two lines mix.
                    match end {
                        Ok(Done::Passed) => println!("test {name} ... ok"),
                        // The gate counts this line among its skips.
                        Ok(Done::Skipped(what)) => {
                            println!("{name}: skipped: needs {what}\ntest {name} ... ok");
                            skipped.lock().unwrap().push(what);
                        }
                        Err(why) => {
                            println!("test {name} ... FAILED");
                            failed.lock().unwrap().push((name, why));
                        }
                    }
                }
            });
        }
    });
    let (mut failed, mut skipped) = (failed.into_inner().unwrap(), skipped.into_inner().unwrap());
    failed.sort_unstable();
    skipped.sort_unstable();
    let passed = tests.len() - failed.len();
    let mut out = String::new();
    if !failed.is_empty() {
        out.push_str("\nfailures:\n");
        for (name, why) in &failed {
            writeln!(out, "---- {name} ----\n{why}\n").unwrap();
        }
    }
    for what in skipped.chunk_by(|a, b| a == b) {
        writeln!(out, "\n{} of them did not run here: no {}", what.len(), what[0]).unwrap();
    }
    let word = if failed.is_empty() { "ok" } else { "FAILED" };
    let (bad, rest) = (failed.len(), total - tests.len());
    println!(
        "{out}\ntest result: {word}. {passed} passed; {bad} failed; 0 ignored; 0 measured; \
         {rest} filtered out"
    );
    if failed.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(101) }
}
