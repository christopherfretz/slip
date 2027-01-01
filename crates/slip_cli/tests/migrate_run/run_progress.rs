//! WP-1009 (`spec/landed/migrate/WP-1009.md`): a run says where it is.
use super::conflict_list::{TAKEN, items};
use super::refused_openings::{ENGINE, FN, MASK, command, header};
use super::wp438_judge::run_text;
use super::wp463_ladders::rows;
use super::*;
use std::cell::Cell;

#[path = "../common/progress_lines.rs"]
mod progress_lines;
use progress_lines::by_the_clock;

const H: &str = "#pragma once\nnamespace legacy {\ninline int one() { return 1; }\n\
    inline int two() { return one() + 1; }\n}\n";
/// Four sources. Nothing speaks against it.
const FOUR: [(&str, &str); 4] = [
    ("b.cpp", "#include \"h.h\"\nint b() { return legacy::one(); }\n"),
    ("c.cpp", "#include \"h.h\"\nint c() { return legacy::two(); }\n"),
    ("d.cpp", "#include \"h.h\"\nnamespace legacy { int d() { return two(); } }\n"),
    ("h.h", H),
];
const MAIN: &str = "#include \"h.h\"\nint main() { return legacy::two() - 2; }\n";
/// The destination of `T` has another.
const TWO_T: &str =
    "#include \"dep/neu.h\"\nnamespace legacy { struct T {}; T t; }\nint main() {}\n";
/// The steps of a run that publishes its first image, with what each counts.
const STEPS: [(&str, &str); 17] = [
    ("steps file", "lines"),
    ("store", ""),
    ("database", "entries"),
    ("compilers", "commands"),
    ("survey", "units"),
    ("survey, read", "readers"),
    ("fold 1", "readers"),
    ("plan 1", "units"),
    ("plan 1, read", "readers"),
    ("reduce 1", "readers"),
    ("plain map", "units"),
    ("plain map, read 1", "readers"),
    ("image 1", "edits"),
    ("judgment 1", "readers"),
    ("judgment 1, read", "readers"),
    ("compiled comparison 1", "readers"),
    ("publication", "files"),
];

thread_local! {
    static SPEAKS: Cell<bool> = const { Cell::new(false) };
}

/// `args`, with `--quiet` for a `migrate run`: what the other tests say about standard
/// error is about the rest of it. The tests of this file ask for the lines.
pub(super) fn given(args: &[OsString]) -> Vec<OsString> {
    let quiet = args.starts_with(&os(&["migrate", "run"])) && !SPEAKS.get();
    args.iter().cloned().chain(quiet.then(|| "--quiet".into())).collect()
}

/// What `run` gives, with the lines of the steps on standard error.
pub(super) fn aloud<T>(run: impl FnOnce() -> T) -> T {
    SPEAKS.set(true);
    let ran = run();
    SPEAKS.set(false);
    ran
}

/// A run, and the files that it leaves beside its result.
pub(super) struct Ran {
    pub(super) code: i32,
    pub(super) err: String,
    pub(super) log: String,
    times: Value,
}

pub(super) fn run(
    root: &Path,
    main: &str,
    steps: &str,
    files: &[(&str, &str)],
    more: &[&str],
) -> Ran {
    let rounds = root.join("rounds").display().to_string();
    let engine =
        ["--judged-control", "--outcome-digest", "only", "--rounds-dir", &rounds, "-j", "2"];
    let options = [&engine[..], more].concat();
    SPEAKS.set(true);
    let (code, said) = run_text(root, "40", main, steps, files, (&options, "c++20"), |_| {});
    SPEAKS.set(false);
    let out = fs::read_to_string(root.join("stdout")).unwrap();
    let err = said.strip_prefix(&out).unwrap()[1..].to_owned();
    Ran::read(root, code, err)
}

impl Ran {
    fn read(root: &Path, code: i32, err: String) -> Self {
        let log = fs::read_to_string(root.join("rounds/run.log")).unwrap();
        let times = fs::read(root.join("rounds/run-times.json")).unwrap();
        // No path is in it, and no name of the source.
        let text = String::from_utf8(times.clone()).unwrap();
        assert!(!text.contains(root.to_str().unwrap()) && !text.contains('/'), "{text}");
        assert!(!text.contains(".cpp") && !text.contains("legacy"), "{text}");
        Self { code, err, log, times: json::parse(&times).unwrap() }
    }

    /// The names of the steps in the order of the step times.
    fn steps(&self) -> Vec<&str> {
        rows(&self.times, "steps").iter().map(|step| get_str(step, "name").unwrap()).collect()
    }

    fn end(&self) -> [&str; 2] {
        ["end", "last_step"].map(|key| get_str(&self.times, key).unwrap())
    }

    /// The lines of standard error that are of the run's steps, but for those of the clock.
    fn said(&self) -> Vec<&str> {
        let of_steps = self.err.lines().filter(|line| line.starts_with("slip: ["));
        of_steps.filter(|line| !by_the_clock(line)).collect()
    }
}

/// `<number><rest>`, where the number is one.
fn number(text: &str) -> Option<(f64, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    Some((text[..end].parse().ok()?, &text[end..]))
}

/// §1, §4, §5 (T1, T2): each step says that it starts and that it is done, the log has the
/// lines with their time, and the step times have each step.
#[test]
fn wp1009_every_step_says_its_start_and_its_end() {
    let root = test_root("wp1009-steps");
    let ran = run(&root, MAIN, "", &FOUR, &[]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(ran.steps(), STEPS.map(|(name, _)| name));
    let said = ran.said();
    assert_eq!(said.len(), 2 * STEPS.len(), "{said:#?}");
    for (lines, (name, what)) in said.chunks(2).zip(STEPS) {
        let start = lines[0].strip_prefix(&format!("slip: [{name}] start")).unwrap();
        // These do not know at their start how many there are.
        let later = ["lines", "", "entries", "files"].contains(&what);
        assert_eq!(start.is_empty(), later, "{lines:?}");
        assert!(start.is_empty() || start.ends_with(&format!(" {what}")), "{lines:?}");
        let done = lines[1].strip_prefix(&format!("slip: [{name}] done: ")).unwrap();
        let (count, rest) = number(done).unwrap();
        if what.is_empty() {
            assert!(rest.starts_with(" s, top process "), "{lines:?}");
            continue;
        }
        assert!(
            count >= 1.0 || ["steps file", "compiled comparison 1"].contains(&name),
            "{lines:?}"
        );
        if ["units", "readers"].contains(&what) {
            // The digest judges, so no reader is left for the compiler.
            let left = if name == "compiled comparison 1" { 0.0 } else { 4.0 };
            assert!((count - left).abs() < 0.1, "{lines:?}");
        }
        let rest = rest.strip_prefix(&format!(" {what}, ")).unwrap();
        let (_, rest) = number(rest).unwrap();
        let (memory, rest) = number(rest.strip_prefix(" s, top process ").unwrap()).unwrap();
        assert!(memory > 1.0 && rest == " MiB", "{lines:?}");
    }

    let mut log = ran.log.lines();
    let first = log.next().unwrap();
    let options = ", -j 2, 4 database entries, started ";
    assert!(first[9..].starts_with("slip ") && first.contains(options), "{first}");
    for line in ran.log.lines() {
        let time = line.as_bytes();
        let digits = [0, 1, 3, 4, 6, 7].iter().all(|&at| time[at].is_ascii_digit());
        assert!(digits && [time[2], time[5], time[8]] == *b":: ", "{line}");
    }
    let of_steps: Vec<_> = log.map(|line| &line[9..]).collect();
    // Each line of standard error is in it, in the same order.
    let mut rest = of_steps.iter();
    for line in said {
        assert!(rest.any(|other| *other == line), "{line}: {}", ran.log);
    }
    // Each job has a line at its end, with its file and what it used.
    let main = root.join("src/m.cpp").display().to_string();
    for (step, job) in [("survey", "map"), ("plan 1", "map"), ("judgment 1", "verify")] {
        let start = format!("slip: [{step}] {job} {main}: ");
        let line = of_steps.iter().find(|line| line.starts_with(&start)).unwrap();
        assert!(line.contains(" s, cpu ") && line.contains(" MiB, "), "{line}");
        assert!(line.ends_with(", ok"), "{line}");
    }
    assert!(ran.log.contains("slip: [fold 1] 3 movers, 0 stayers, "), "{}", ran.log);
    // The sources and the header, not the one directory that `--owned` names.
    assert!(ran.log.contains("slip: [survey, read] 5 owned files, --owned paths: 1\n"));
    let offers = of_steps.iter().find_map(|line| line.strip_suffix(" offers")).unwrap();
    let offers = offers.strip_prefix("slip: [plan 1, read] ").unwrap();
    assert!(offers.parse::<u64>().unwrap() > 0, "{offers}");
    // Nothing is compiled. The line of such a job is in `wp1009_a_comparison_says_its_outcome`.
    assert!(!ran.log.contains("] compile "), "{}", ran.log);
    assert_eq!(ran.end(), ["exit 0", "publication"]);
}

/// What a run gives, without the times in its summary.
pub(super) fn results(root: &Path) -> Vec<(String, Vec<u8>)> {
    let files = [
        "stdout",
        "exit",
        "final.patch",
        "vfs.json",
        "rounds/conflicts.json",
        "rounds/conflicts.txt",
        "rounds/steps.proposed",
        "rounds/steps.next",
    ];
    let read = |file: &str| Some((file.to_owned(), fs::read(root.join(file)).ok()?));
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let summary = json::write_pretty(&untimed(&summary)).unwrap().into_bytes();
    files.iter().filter_map(|file| read(file)).chain([("summary".into(), summary)]).collect()
}

/// `doc` without the seconds and the sizes that no two runs share.
fn untimed(doc: &Value) -> Value {
    let measured = |key: &str| {
        ["_ns", "seconds", "rss", "_bytes"].iter().any(|end| key.ends_with(end))
            || ["metrics", "emitted_time", "peak"].iter().any(|part| key.contains(part))
    };
    match doc {
        Value::Object(fields) => {
            let left = fields.iter().filter(|(key, _)| !measured(key));
            Value::Object(left.map(|(key, value)| (key.clone(), untimed(value))).collect())
        }
        Value::Array(rows) => Value::Array(rows.iter().map(untimed).collect()),
        other => other.clone(),
    }
}

/// §1, §6 (T3, T4): `--quiet` leaves the files and no line, `-v` has every line, and the
/// result is the same, that of a run that publishes and that of one with a list.
#[test]
fn wp1009_quiet_says_nothing_and_changes_nothing() {
    let neu = TAKEN.replace("neu", "acme");
    let listed = [("dep/neu.h", &*neu)];
    for (name, main, files) in [("fine", MAIN, &FOUR[..]), ("listed", TWO_T, &listed)] {
        let root = test_root(&format!("wp1009-quiet-{name}"));
        let run = |more: &[&str]| {
            let ran = run(&root, main, "", files, more);
            let results = results(&root);
            for dir in ["store", "rounds"] {
                fs::remove_dir_all(root.join(dir)).unwrap();
            }
            (ran, results)
        };
        let ((said, result), (quiet, of_quiet)) = (run(&[]), run(&["--quiet"]));
        assert_eq!(quiet.said(), [""; 0]);
        assert_eq!(result, of_quiet);
        assert_eq!((quiet.steps(), quiet.end()), (said.steps(), said.end()));
        assert!(quiet.log.contains("slip: [publication] done: "), "{}", quiet.log);
        // The rest of standard error is what it was.
        let rest = |err: &str| {
            let lines = err.lines().filter(|line| !line.starts_with("slip: ["));
            lines.map(ToOwned::to_owned).collect::<Vec<_>>()
        };
        assert_eq!(rest(&said.err), quiet.err.lines().collect::<Vec<_>>());
        let (all, of_all) = run(&["-v"]);
        assert_eq!(of_all, result);
        assert!(all.said().iter().any(|line| line.contains("h.cpp") || line.contains("m.cpp: ")));
        let of_log = all.log.lines().filter(|line| line[9..].starts_with("slip: ["));
        assert_eq!(all.said().len(), of_log.filter(|line| !by_the_clock(line)).count());
        assert_eq!(said.code, i32::from(name == "listed"), "{}", said.err);
    }
}

/// §5 (T7): a run that ends with a list has the step that made it.
#[test]
fn wp1009_a_run_with_a_list_has_its_steps() {
    let root = test_root("wp1009-list");
    let neu = TAKEN.replace("neu", "acme");
    let ran = run(&root, TWO_T, "", &[("dep/neu.h", &neu)], &["--look-past", "0"]);
    assert_eq!(ran.code, 1, "{}", ran.err);
    assert_eq!(ran.steps()[15..], ["compiled comparison 1", "list 1", "publication"]);
    assert_eq!(ran.end(), ["exit 1", "publication"]);
    let list = json::parse(&fs::read(root.join("rounds/conflicts.json")).unwrap()).unwrap();
    let line = format!("slip: [list 1] done: {} items, ", items(&list).len());
    assert!(ran.err.contains(&line), "{}", ran.err);
    let why = "slip: [publication] exit 1: nothing is published: conflicts, 0 plan gaps\n";
    assert!(ran.log.contains(why), "{}", ran.log);
}

/// §4: a run that does not get the store leaves the files of the run that has it, and
/// no other step looks as if it had failed.
#[test]
fn wp1009_a_run_that_does_not_get_the_store_leaves_the_log() {
    let root = test_root("wp1009-busy");
    let first = run(&root, MAIN, "", &FOUR, &[]);
    assert_eq!(first.code, 0, "{}", first.err);
    let store = root.join("store");
    let held = Store::open(&store, Access::Exclusive).unwrap();
    let second = run(&root, MAIN, "", &FOUR, &[]);
    drop(held);
    assert!(second.code == 3 && second.err.contains("busy"), "{} {}", second.code, second.err);
    assert_eq!(second.log, first.log);
    assert_eq!(second.times, first.times);
    let said = second.said();
    assert!(said[1].starts_with("slip: [steps file] done: "), "{said:?}");
    assert!(said.len() == 4 && said[3].starts_with("slip: [store] failed: "), "{said:?}");
}

/// §4: the log has why a run failed that ends with a status and no error: here an owned
/// file that no unit reads.
#[test]
fn wp1009_the_log_says_why_a_closure_gap_run_failed() {
    let root = test_root("wp1009-gap");
    let lone = ("lone.inl", "namespace legacy { inline int lone() { return 0; } }\n");
    let ran = run(&root, MAIN, "", &[&FOUR[..], &[lone]].concat(), &[]);
    assert!(ran.code == 2 && ran.err.contains("closure_gap"), "{} {}", ran.code, ran.err);
    let file = root.join("src/lone.inl").display().to_string();
    let why = "slip: [survey, read] failed: closure_gap: read by no unit of the run: ";
    assert!(ran.log.contains(&format!("{why}{file}\n")), "{}", ran.log);
    assert!(ran.said().pop().unwrap().starts_with("slip: [survey, read] failed: 4 of 4, "));
    assert_eq!(ran.end(), ["failure", "survey, read"]);
}

/// §4: the job of a compiled comparison says what came of it.
#[test]
fn wp1009_a_comparison_says_its_outcome() {
    // The comparison of the compiled code is what this test is about.
    let _judge = one_pass::by_compiler();
    let root = test_root("wp1009-outcome");
    let main = "namespace legacy { const char *f() { return __PRETTY_FUNCTION__; } }\n\
        int main() { return *legacy::f() == 'x'; }\n";
    let ran = run(&root, main, "", &[], &[]);
    let lines = ran.log.lines().filter(|line| line.contains("] compile "));
    let lines: Vec<_> = lines.collect();
    assert!(lines.iter().any(|line| line.contains("differs: ")), "{lines:#?} {}", ran.err);
    let one = "slip: [compiled comparison 1] done: 1 readers, ";
    assert!(ran.said().iter().any(|line| line.starts_with(one)), "{}", ran.err);

    let root = test_root("wp1009-outcome-equal");
    let ran = run(&root, MAIN, "", &FOUR, &[]);
    let start =
        format!("slip: [compiled comparison 1] compile {}: ", root.join("src/m.cpp").display());
    let line = ran.log.lines().map(|line| &line[9..]).find(|line| line.starts_with(&start));
    assert!(line.unwrap().ends_with(" s, equal"), "{}", ran.log);
}

/// §5 (T7): a run that fails in its plan names the step that failed.
#[test]
fn wp1009_a_run_that_fails_names_its_last_step() {
    let root = test_root("wp1009-failure");
    let main = "#include \"../outside.h\"\nnamespace legacy { int f() { return g(); } }\n";
    let outside =
        [("../outside.h", "#pragma once\nnamespace legacy { inline int g() { return 1; } }\n")];
    let ran = run(&root, main, "", &outside, &[]);
    assert_eq!(ran.code, 2, "{}", ran.err);
    assert!(
        ran.err.contains("\nslip: migrate run: fold: unlisted_declaring_file: "),
        "{}",
        ran.err
    );
    assert_eq!(ran.end(), ["failure", "fold 1"]);
    let last = ran.said().pop().unwrap();
    assert!(last.starts_with("slip: [fold 1] failed: "), "{last}");
    assert!(ran.log.contains("slip: [fold 1] failed: fold: unlisted_declaring_file: "));
    assert!(ran.log.lines().last().unwrap().contains(" end of the run: failure, "), "{}", ran.log);
}

/// §1 (T8): `Mask` stays, as no cut takes `Fn` out of its opening, and `Late` for the
/// `stay` line. An image with a mover that stays reads the definition sets again, one step.
#[test]
fn wp1009_the_definition_sets_are_a_step() {
    let root = test_root("wp1009-stay");
    let mut files = header(&[FN, MASK, "class Late {};\n"].concat(), true);
    files.push((
        "m.cpp",
        "#include \"a.h\"\nint main() { return legacy::Mask().bits - 1; }\n".into(),
    ));
    let options = [ENGINE, &["--back-out"]].concat();
    let mut args = command(&root, &files, "c++20", &options);
    let steps = root.join("steps");
    fs::write(&steps, "stay legacy::Late\n").unwrap();
    args.extend(["--steps".into(), steps.into()]);
    SPEAKS.set(true);
    let (code, _, err) = run_slip_env(&args, Some("1"));
    SPEAKS.set(false);
    let ran = Ran::read(&root, code, err);
    let step = "definition sets, re-read 1";
    let said = ran.said();
    let said = said.iter().filter(|line| line.starts_with(&format!("slip: [{step}] ")));
    let [start, done] = said.collect::<Vec<_>>()[..] else { panic!("{}", ran.err) };
    assert!(start.ends_with(" readers") && done.contains("] done: "), "{start} {done}");
    let steps = ran.steps();
    let at = |name| steps.iter().position(|step| *step == name).unwrap();
    assert!(at("plain map") < at(step) && at(step) < at("judgment 1"), "{steps:?}");
    assert!(ran.log.contains(&format!("slip: [{step}] for units that stay: ")), "{}", ran.log);
}
