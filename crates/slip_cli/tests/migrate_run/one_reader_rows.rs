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
use super::unplanned_reader::{apply, value_of};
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

/// `one.cpp` reads `own.h` alone, and `main.cpp` reads it below `more.h`. The worker takes the
/// larger reader first (`spec/exec.md` §6), so a long comment in `one.cpp` turns the order.
fn judged(tag: &str, main_is_first: bool, [dep, more]: [&str; 2]) -> (Option<i32>, Ran) {
    let comment = if main_is_first { String::new() } else { "// larger than main\n".repeat(100) };
    let one = comment + ONE;
    let files = [
        ("own.h", OWN),
        ("dep/dep.h", dep),
        ("more.h", more),
        ("one.cpp", one.as_str()),
        ("main.cpp", MAIN),
    ];
    let compiler = oracle::oracle().as_command_word();
    let tag = format!("rows-{tag}-{main_is_first}");
    let (code, ran) =
        run_to_end(compiler, ["legacy", "acme"], &tag, &files, "", &ONE_WORKER, "c++17");
    let units = rows(&ran.summary, "units").iter().map(|u| file(u, "main_path"));
    let order = if main_is_first { ["main.cpp", "one.cpp"] } else { ["one.cpp", "main.cpp"] };
    assert_eq!(units.collect::<Vec<_>>(), order, "{}", ran.out);
    (code, ran)
}

fn file<'a>(of: &'a Value, path: &str) -> &'a str {
    Path::new(get_str(of, path).unwrap()).file_name().unwrap().to_str().unwrap()
}

/// `more.h` adds an overload that moves too: each reader has its own set, and both keep it.
#[test]
fn wp1090_each_reader_of_one_worker_keeps_its_own_set() {
    let more = "#pragma once\n#include \"dep/dep.h\"\n\
                namespace legacy { inline int zip(third::Far) { return 9; } }\n";
    let dep = "#pragma once\nnamespace third { struct Far { int n; }; }\n";
    for main_is_first in [false, true] {
        let (code, ran) = judged("own", main_is_first, [dep, more]);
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

/// `dep.h` with a `zip` of the destination. `main` alone reads it, and `more.h` with a `zap` that
/// moves.
fn beside(zip: &str) -> [String; 2] {
    let more = "#pragma once\n#include \"dep/dep.h\"\n\
                namespace legacy { inline int zap(third::Far) { return 9; } }\n";
    let far = "#pragma once\nnamespace third { struct Far { int n; }; }\n";
    [format!("{far}namespace acme {{ {zip} }}\n"), more.to_owned()]
}

/// The `zip` of the destination fits the call of `main` better, so the set of `main` at the
/// place is another one after the move, and so is the function. The sets at `zap` differ between
/// the readers and stay as they are: with the rows of another reader that place is refused too.
fn refused(main_is_first: bool) {
    let [dep, more] = beside("inline int zip(long) { return 9; }");
    let (code, ran) = judged("refused", main_is_first, [&*dep, &*more]);
    assert_eq!(code, Some(1), "{}", ran.out);
    assert_eq!(ran.patch(), "", "{}", ran.out);
    assert_eq!(get_u64(&ran.summary, "decided_by_records"), Some(1), "{}", ran.out);
    let round = &rows(&ran.summary, "rounds")[0];
    let control = get_field(get_field(round, "site_ladders").unwrap(), "judged_control").unwrap();
    let unpublished = get_field(control, "unpublished").unwrap();
    let [reader] = rows(unpublished, "readers") else { panic!("{}", ran.out) };
    assert_eq!(file(reader, "main"), "main.cpp", "{}", ran.out);
    // The name is bound to another set, which its row says, and the comparison finds the same in
    // the template and in its instance.
    let mut causes: Vec<_> =
        rows(reader, "rows").iter().map(|row| get_str(row, "reason").unwrap()).collect();
    // They are in the order of digests that have the files' paths in them.
    causes.sort_unstable();
    assert_eq!(causes, ["binding", "finding", "finding"], "{}", ran.out);
    let places: Vec<_> = rows(unpublished, "slots").iter().map(|s| get_u64(s, "lo")).collect();
    let zip = OWN.find("legacy::zip(v)").map(|lo| lo as u64);
    assert_eq!(places, [zip], "a place that a reader has no answer for: {}", ran.out);
}

#[test]
fn wp1090_the_second_reader_is_refused_by_its_own_row() {
    refused(false);
}

#[test]
fn wp1090_the_first_reader_is_refused_by_its_own_row() {
    refused(true);
}

/// WP-1128: no call takes the `zip` of the destination. The set of `main` is another one, but
/// each call finds the function that it found. The digest of `main` is equal and settles the
/// name, and the other reader has nothing to settle. The program keeps its value.
#[test]
fn wp1128_a_set_with_one_more_function_that_no_call_takes_is_published() {
    let [dep, more] = beside("inline int zip(third::Far) { return 9; }");
    for main_is_first in [false, true] {
        let (code, ran) = judged("published", main_is_first, [&*dep, &*more]);
        assert_eq!(code, Some(0), "{}", ran.out);
        let value = || value_of(&ran.root, "src", &["one.cpp", "main.cpp"], "c++17");
        assert_eq!(value(), 0);
        apply(&ran.root);
        assert_eq!(value(), 0, "{}", ran.patch());
        let counts = ["decided_by_records", "decided_by_digest_over_records"];
        let counts = counts.map(|by| get_u64(&ran.summary, by));
        assert_eq!(counts, [Some(1), Some(1)], "{}", ran.out);
        let [told] = rows(&ran.summary, "overruled_records") else { panic!("{}", ran.out) };
        assert_eq!(file(told, "reader"), "main.cpp", "{}", ran.out);
        let kinds = rows(told, "rows").iter().map(|row| get_str(row, "kind").unwrap());
        assert!(kinds.into_iter().any(|kind| kind == "denotes_other"), "{}", ran.out);
    }
}
