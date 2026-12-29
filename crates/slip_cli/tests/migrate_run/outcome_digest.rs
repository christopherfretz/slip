//! WP-953, `spec/landed/migrate/WP-953.md`: `--outcome-digest`. The front end's
//! digest of what a reader resolves to decides it before its compiler does.
use super::emitted_images::{ABSENT, Compiler, Ran, clang, failing};
use super::equal_undecided::Case;
use super::wp463_ladders::rows;
use super::*;

const JUDGED: [&str; 2] = ["--judged-control", "--closed-world"];
const FIRST: [&str; 2] = ["--outcome-digest", "first"];
const ONLY: [&str; 2] = ["--outcome-digest", "only"];
/// A function that moves and one that calls it.
const DEP: &str = "#pragma once\nnamespace legacy { inline int f(int a) { return a + 1; } }\n";
const MAIN: &str = "#include \"dep/dep.h\"\nint main() { return legacy::f(6) - 7; }\n";

/// A run with a compiler that compiles nothing.
fn without_a_compiler(tag: &str, files: &[(&'static str, &str)], options: &[&str]) -> (i32, Ran) {
    let tools = test_root(&format!("wp953-tools-{tag}"));
    let absent = Compiler { path: ABSENT.into(), ..clang() };
    let fails = format!("{ABSENT}={}", failing(&tools).display());
    let options = [&JUDGED[..], &["--compiler", &fails], options].concat();
    let case = Case::new(&format!("wp953-{tag}"), files);
    let (code, _, ran) = case.run_beside(&absent, "c++20", &options, "\"-c\"", &[]);
    (code, ran)
}

fn count(ran: &Ran, key: &str) -> Option<u64> {
    get_u64(&ran.summary, key)
}

#[test]
fn probe() {
    for options in [FIRST, ONLY] {
        let (code, ran) =
            without_a_compiler(options[1], &[("m.cpp", MAIN), ("dep/dep.h", DEP)], &options);
        println!("{code} {}", ran.said);
    }
}
