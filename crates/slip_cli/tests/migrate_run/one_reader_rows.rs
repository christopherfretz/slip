//! WP-1090: a judgment worker reads only its reader's rows of the place-by-reader table
//! (`spec/landed/exec/WP-1090.md`). A worker ends after `--worker-jobs` jobs, 1 by default. With
//! more of them and `-j 1` one worker judges both readers of an edited header, and for the
//! second one it needs other rows than those it has kept. Every expected value here is that of
//! a worker with the rows of all readers.
//!
//! `zip(v)` in `go` is looked up at the definition and again for the argument. The rows of the
//! place say for each reader that the set found at the definition must be the one it had, and
//! the two readers have different sets there. A reader that is asked without its row, or by the
//! row of the other one, gives no answer for its place, and the image is refused for that.
use super::judged_runs::{JUDGED, Ran, run_to_end};
use super::wp463_ladders::rows;
use super::*;

/// The one judged pass, with a worker that lives longer than its first job.
const ONE_WORKER: [&str; 7] =
    [JUDGED[0], JUDGED[1], JUDGED[2], JUDGED[3], JUDGED[4], "--worker-jobs", "100"];

const OWN: &str = "#pragma once\nnamespace legacy {\n\
     template <class T> int zap(const T &v) { return v + 4; }\n\
     template <class T> int og(const T &v) { return zap(v) + legacy::zap(v) - 14; }\n\
     template <class T> int zip(const T &v) { return v + 4; }\n\
     template <class T> int go(const T &v) { return zip(v) + legacy::zip(v) - 14; }\n}\n";
const ONE: &str = "#include \"own.h\"\nint one() { return legacy::go(3) + legacy::og(3); }\n";
const MAIN: &str = "#include \"more.h\"\n#include \"own.h\"\nint one();\n\
     int main() { return legacy::go(3L) + legacy::og(3L) + one(); }\n";

/// `one` reads `own.h` alone and `main` reads it below `more`. The files' names say which of
/// them is the first reader.
fn judged(tag: &str, [one, main]: [&str; 2], more: [&str; 2]) -> (Option<i32>, Ran) {
    let files =
        [("own.h", OWN), ("dep/dep.h", more[0]), ("more.h", more[1]), (one, ONE), (main, MAIN)];
    let compiler = oracle::oracle().as_command_word();
    let names = ["legacy", "acme"];
    run_to_end(compiler, names, &format!("rows-{tag}"), &files, "", &ONE_WORKER, "c++17")
}

/// `more.h` adds an overload that moves too: each reader has its own set, and both keep it.
#[test]
fn wp1090_each_reader_of_one_worker_keeps_its_own_set() {
    let more = "#pragma once\n#include \"dep/dep.h\"\n\
                namespace legacy { inline int zip(third::Far) { return 9; } }\n";
    let dep = "#pragma once\nnamespace third { struct Far { int n; }; }\n";
    for (tag, names) in [("own", ["a.cpp", "b.cpp"]), ("own-turned", ["b.cpp", "a.cpp"])] {
        let (code, ran) = judged(tag, names, [dep, more]);
        assert_eq!(code, Some(0), "{}", ran.out);
        assert_eq!(get_u64(&ran.summary, "decided_by_records"), Some(2), "{}", ran.out);
        assert_eq!(ran.end().movers, 5);
        let patch = ran.patch();
        let new = patch.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++"));
        let mut new: Vec<_> = new.collect();
        new.sort_unstable();
        let expected = [
            "+int main() { return acme::go(3L) + acme::og(3L) + one(); }",
            "+int one() { return acme::go(3) + acme::og(3); }",
            "+namespace acme {",
            "+namespace acme { inline int zip(third::Far) { return 9; } }",
            "+template <class T> int go(const T &v) { return zip(v) + acme::zip(v) - 14; }",
            "+template <class T> int og(const T &v) { return zap(v) + acme::zap(v) - 14; }",
        ];
        assert_eq!(new, expected, "{}", ran.out);
    }
}

/// The destination has a `zip` in a read-only header that `main` alone reads, so the set of
/// `main` at the place is another one after the move. The sets at `zap` differ between the
/// readers and stay as they are: with the rows of another reader that place is refused too.
fn refused(tag: &str, names: [&str; 2]) {
    let dep = "#pragma once\nnamespace third { struct Far { int n; }; }\n\
               namespace acme { inline int zip(third::Far) { return 9; } }\n";
    let more = "#pragma once\n#include \"dep/dep.h\"\n\
                namespace legacy { inline int zap(third::Far) { return 9; } }\n";
    let (code, ran) = judged(tag, names, [dep, more]);
    assert_eq!(code, Some(1), "{}", ran.out);
    assert_eq!(ran.patch(), "", "{}", ran.out);
    assert_eq!(get_u64(&ran.summary, "decided_by_records"), Some(1), "{}", ran.out);
    let round = &rows(&ran.summary, "rounds")[0];
    let control = get_field(get_field(round, "site_ladders").unwrap(), "judged_control").unwrap();
    let unpublished = get_field(control, "unpublished").unwrap();
    let [reader] = rows(unpublished, "readers") else { panic!("{}", ran.out) };
    let main = Path::new(get_str(reader, "main").unwrap()).file_name().unwrap();
    assert_eq!(main.to_str(), Some(names[1]), "{}", ran.out);
    // The name is bound to another set, which its row says, and the comparison finds the same.
    let mut causes: Vec<_> =
        rows(reader, "rows").iter().map(|row| get_str(row, "reason").unwrap()).collect();
    // They are in the order of digests that have the files' paths in them.
    causes.sort_unstable();
    assert_eq!(causes, ["binding", "finding"], "{}", ran.out);
    let places: Vec<_> = rows(unpublished, "slots").iter().map(|s| get_u64(s, "lo")).collect();
    let zip = OWN.find("legacy::zip(v)").map(|lo| lo as u64);
    assert_eq!(places, [zip], "a place that a reader has no answer for: {}", ran.out);
}

#[test]
fn wp1090_the_second_reader_is_refused_by_its_own_row() {
    refused("second", ["a.cpp", "b.cpp"]);
}

#[test]
fn wp1090_the_first_reader_is_refused_by_its_own_row() {
    refused("first", ["b.cpp", "a.cpp"]);
}
