//! WP-1119 (`spec/landed/migrate/WP-1119.md`): a reader whose parse of the unchanged source has
//! other digests than the map's is judged again in a fresh process, and only an attempt with
//! the map's digests gives a verdict.
use super::conflict_list::{items, what};
use super::one_pass::ONE_PASS;
use super::without_a_verdict::{AMBIGUOUS, B, C, CALL, MAIN, Ran, failing};
use super::wp438_judge::run_to_end;
use super::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::process::Command;

/// `slip_cli::verify_job::map_digests::FIRST_ENV`.
const FIRST: &str = "SLIP_HARNESS_FAIL_R2_FIRST";
const ONE_WORKER: &[&str] = &["--worker-jobs", "16"];
/// The call of this reader has another target in the image: `acme::two(char)`.
const REFUSED: &str = "namespace acme { int two(char){return 5;} }\n\
    namespace legacy { int two(int){return 2;} }\n\
    int c(){return legacy::two('x');}\n";

thread_local! {
    static TIMES: Cell<Option<u64>> = const { Cell::new(None) };
}

/// How many attempts at the named unit fail in the runs of this thread.
pub(super) fn given(command: &mut Command) {
    command.env_remove(FIRST);
    if let Some(times) = TIMES.get() {
        command.env(FIRST, times.to_string());
    }
}

type Files<'a> = &'a [(&'a str, &'a str)];

/// A run in which R2 fails for the first `times` attempts at the unit.
fn run(tag: &str, files: Files<'_>, fails: Option<(&'static str, u64)>, more: &[&str]) -> Ran {
    let root = test_root(&format!("wp1119-{tag}"));
    for (file, _) in files {
        fs::create_dir_all(root.join("src").join(file).parent().unwrap()).unwrap();
    }
    let [rounds, declared] = ["rounds", "declared"].map(|f| root.join(f).display().to_string());
    let places = ["--rounds-dir", &rounds, "--declared", &declared];
    let options = [ONE_PASS, &places, more].concat();
    let main = [AMBIGUOUS, CALL, MAIN].concat();
    TIMES.set(fails.map(|(_, times)| times));
    let (code, said, summary) = failing(fails.map(|(unit, _)| unit), || {
        run_to_end(&root, "3", &main, "", files, (&options, "c++17"), |_| {})
    });
    TIMES.set(None);
    Ran { root, code, said, summary }
}

const PLAIN: Files<'_> = &[("b.cpp", B), ("c.cpp", C)];

fn judgments(ran: &Ran) -> u64 {
    get_u64(ran.control(), "judgments").unwrap()
}

/// `readers`, `attempts` and `without_a_verdict_after`, which the two reports have alike.
fn counted(ran: &Ran) -> Option<[u64; 3]> {
    let of = |v: &Value| {
        let again = get_field(v, "judged_again")?;
        let names = ["readers", "attempts", "without_a_verdict_after"];
        Some(names.map(|name| get_u64(again, name).unwrap()))
    };
    assert_eq!(of(&ran.summary), of(ran.control()));
    of(&ran.summary)
}

/// The lines of the log that have `text`.
fn logged(ran: &Ran, text: &str) -> Vec<String> {
    let log = fs::read_to_string(ran.root.join("rounds/run.log")).unwrap();
    log.lines().filter(|line| line.contains(text)).map(str::to_owned).collect()
}

/// The ends of the lines that say who is judged again.
fn again(ran: &Ran) -> Vec<String> {
    let src = format!("{}/", ran.root.join("src").display());
    let end = |line: String| line.split_once("reader judged again: ").unwrap().1.replace(&src, "");
    logged(ran, "reader judged again: ").into_iter().map(end).collect()
}

fn patch(ran: &Ran) -> Vec<u8> {
    fs::read(ran.root.join("final.patch")).unwrap()
}

/// The files of evidence, by name, each with the root of the run taken out.
fn evidence(ran: &Ran) -> BTreeMap<String, String> {
    let root = ran.root.display().to_string();
    let files = fs::read_dir(ran.root.join("rounds")).unwrap().map(|entry| entry.unwrap());
    let named = files.map(|file| (file.file_name().into_string().unwrap(), file.path()));
    let ours = named.filter(|(name, _)| name.starts_with("source-digest."));
    ours.map(|(name, path)| (name, fs::read_to_string(path).unwrap().replace(&root, ""))).collect()
}

/// Without the switch, nobody is judged again and nothing says so.
#[test]
fn wp1119_a_reader_that_fails_once_or_twice_is_accepted_after_it() {
    let whole = run("whole", PLAIN, None, &[]);
    whole.published("c++17");
    assert_eq!((counted(&whole), again(&whole).len(), evidence(&whole).len()), (None, 0, 0));
    let judged = judgments(&whole);
    for times in [1, 2] {
        let ran = run(&format!("fails-{times}"), PLAIN, Some(("c.cpp", times)), &[]);
        // `published` applies the patch.
        let same = [&whole, &ran].map(patch);
        assert_eq!(same[0], same[1]);
        ran.published("c++17");
        assert_eq!(judgments(&ran), judged);
        assert_eq!(counted(&ran), Some([1, times * judged, 0]));
        let line = |k| {
            format!("c.cpp, its pre-image digests were not the map's (declared c.cpp; attempt {k})")
        };
        let lines: Vec<_> = (0..judged).flat_map(|_| (1..=times).map(line)).collect();
        assert_eq!(again(&ran), lines);
        assert_eq!(evidence(&ran).len() as u64, times * judged);
    }
}

/// There is no fourth attempt. The item and its words are those of WP-1072.
#[test]
fn wp1119_a_reader_that_fails_three_times_has_no_verdict() {
    for (tag, times) in [("three", 3), ("always", 1000)] {
        let ran = run(tag, PLAIN, Some(("c.cpp", times)), &[]);
        ran.waits_for_c();
        let judged = judgments(&ran);
        assert_eq!(counted(&ran), Some([1, 2 * judged, 1]));
        assert_eq!(again(&ran).len() as u64, 2 * judged);
        assert_eq!(evidence(&ran).len() as u64, 3 * judged);
        let text = fs::read_to_string(ran.root.join("rounds/conflicts.txt")).unwrap();
        let head = text.split("\n\n").next().unwrap();
        let line = format!(
            "judged again, as the source had other digests than the map's: 1 reader(s), \
             {} more attempt(s), 1 without a verdict after them",
            2 * judged
        );
        assert!(head.lines().any(|l| l == line), "{text}");
    }
}

/// The second attempt refuses what the first had no verdict for, as without the failure.
#[test]
fn wp1119_a_refusal_stays_one() {
    let files = [("b.cpp", B), ("c.cpp", REFUSED)];
    let lists = [None, Some(("c.cpp", 1))].map(|fails| {
        let ran = run(if fails.is_some() { "no-then-no" } else { "no" }, &files, fails, &[]);
        assert_eq!(ran.code, 1, "{}", ran.said);
        for file in ["final.patch", "vfs.json", "declared"] {
            assert!(!ran.root.join(file).exists(), "{file}: {}", ran.said);
        }
        let judged = judgments(&ran);
        assert_eq!(counted(&ran), fails.map(|_| [1, judged, 0]), "{}", ran.said);
        let list = ran.list();
        assert_eq!(get_u64(get_field(&list, "readers").unwrap(), "refused"), Some(1), "{list:?}");
        assert_eq!(get_u64(get_field(&list, "readers").unwrap(), "no_verdict"), Some(0));
        let items = items(&list).iter();
        let said =
            items.map(|i| (what(i).map(str::to_owned), get_str(i, "message").unwrap().to_owned()));
        (judged, said.collect::<Vec<_>>())
    });
    assert_eq!(lists[0], lists[1]);
    assert!(!lists[0].1.is_empty());
}

#[test]
fn wp1119_two_readers_of_one_judgment_are_judged_again() {
    let files = [("one/b.cpp", B), ("two/b.cpp", C)];
    let ran = run("two", &files, Some(("b.cpp", 1)), ONE_WORKER);
    let stop = get_str(&ran.summary, "stop_reason");
    assert_eq!((ran.code, stop), (0, Some("refusal_free")), "{}", ran.said);
    let judged = judgments(&ran);
    assert_eq!(counted(&ran), Some([2, 2 * judged, 0]));
    let lines = again(&ran);
    for unit in ["one/b.cpp, ", "two/b.cpp, "] {
        let of = lines.iter().filter(|line| line.starts_with(unit)).count() as u64;
        assert_eq!(of, judged, "{lines:?}");
    }
}

/// With `--worker-jobs 16` and one job at a time, one process judges every reader, and the
/// reader that is judged again gets another.
#[test]
fn wp1119_the_next_attempt_has_a_process_of_its_own() {
    let ran = run("process", PLAIN, Some(("b.cpp", 2)), ONE_WORKER);
    ran.published("c++17");
    let lines = logged(&ran, "b.cpp is judged in the new process ");
    assert_eq!(lines.len() as u64, 2 * judgments(&ran), "{lines:?}");
    let pid = |text: &str| text.trim().parse::<u32>().unwrap();
    for two in lines.chunks(2) {
        let [first, second] = two else { panic!("{lines:?}") };
        let of = |line: &str| {
            let (now, before) = line.split_once(", after the process ").unwrap();
            [pid(before), pid(now.rsplit(' ').next().unwrap())]
        };
        let ([a, b], [same, c]) = (of(first), of(second));
        assert_eq!(b, same);
        assert!(a != b && b != c && a != c, "{lines:?}");
    }
}

/// Each failed attempt leaves a file, and two that differ from the map in the same way leave
/// the same: here the switch is the only difference.
#[test]
fn wp1119_each_failed_attempt_leaves_what_it_had() {
    let ran = run("evidence", PLAIN, Some(("c.cpp", 2)), &[]);
    let files = evidence(&ran);
    assert_eq!(files.len() as u64, 2 * judgments(&ran), "{files:?}");
    let of = |k: u64| {
        let end = format!(".{k}.txt");
        let found: Vec<_> = files.iter().filter(|(name, _)| name.ends_with(&end)).collect();
        // `source-digest.<reader>.<attempt>.txt`: the other judgments have a number more.
        let first = found.into_iter().find(|(name, _)| name.split('.').count() == 4);
        first.unwrap_or_else(|| panic!("{:?}", files.keys())).1
    };
    assert_eq!(of(1), of(2));
    let lines: Vec<_> = of(1).lines().collect();
    assert_eq!(lines[..2], ["the parse is of this job", "reader /src/c.cpp"]);
    assert!(lines[2].ends_with("(first: declared /src/c.cpp; 1 differ)"), "{lines:?}");
    let group = "group declared /src/c.cpp: a second walk of this parse gives the same";
    assert!(lines.contains(&group), "{lines:?}");
    for (kind, name) in [("unit", " legacy::two()"), ("unit", " c()")] {
        let found = lines.iter().any(|line| line.starts_with(kind) && line.ends_with(name));
        assert!(found, "{name}: {lines:?}");
    }
    let count = |kind: &str| lines.iter().filter(|line| line.starts_with(kind)).count();
    assert!(count("bytes ") == count("unit ") && count("unit ") >= 2, "{lines:?}");
    assert!(lines.iter().all(|line| !line.contains("a second time")), "{lines:?}");
}

/// The program of `docs/requests/KO2-type-in-the-value-of-a-const-array.md`, without its use of `a`.
const KO2: &str = "struct S { int m[3]; };\n\
    template <class T> int f(T, S *s) { const int &n = s->m[1]; return n; }\n\
    constexpr int a[3] = {1, 2, 3};\n";

/// Today's behaviour. The judge's parse evaluates `n` and so meets `int[3]` before `a`, and the
/// map's does not. The front end names the type in the value of `a` after the first. Each
/// attempt has the same odd value, so judging again does not help. With KO2 answered the reader
/// is accepted, and this test turns into that.
#[test]
fn gap_wp1119_const_array_type_by_order() {
    let reader = [KO2, C].concat();
    let ran = run("ko2", &[("b.cpp", B), ("c.cpp", &reader)], None, &[]);
    assert_eq!(ran.code, 1, "{}", ran.said);
    assert!(!ran.root.join("final.patch").exists(), "{}", ran.said);
    let judged = judgments(&ran);
    assert_eq!(counted(&ran), Some([1, 2 * judged, 1]));
    let line =
        |k| format!("c.cpp, its pre-image digests were not the map's (derived c.cpp; attempt {k})");
    let lines: Vec<_> = (0..judged).flat_map(|_| (1..=2).map(line)).collect();
    assert_eq!(again(&ran), lines);
    let files = evidence(&ran);
    assert_eq!(files.len() as u64, 3 * judged);
    for text in files.values() {
        // Also in the second judgment: no attempt reads what R2 refused in the first.
        assert!(text.starts_with("the parse is of this job\n"), "{text}");
        assert_eq!(text.matches("\ngroup ").count(), 1, "{text}");
        assert!(text.contains("a second walk of this parse gives the same"), "{text}");
        assert!(text.contains(" a::<value>\n"), "{text}");
    }

    // The same reader without the template, whose reference the judge's option evaluates.
    let template = KO2.lines().nth(1).unwrap();
    let reader = reader.replace(template, "");
    let ran = run("ko2-plain", &[("b.cpp", B), ("c.cpp", &reader)], None, &[]);
    ran.published("c++17");
    assert_eq!(counted(&ran), None);
}
