//! WP-1072 (`spec/landed/migrate/WP-1072.md`): a reader without a verdict is refused itself.
//! The judged control attributes what the others say as if none were missing, and publishes
//! nothing.
use super::conflict_list::{items, readers, strings, what};
use super::one_pass::ONE_PASS;
use super::unplanned_reader::{apply, value_of};
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::wp636_stays::control;
use super::*;
use std::cell::Cell;
use std::process::Command;

/// `slip_cli::verify_job::map_digests::FAIL_ENV`.
const FAIL_R2: &str = "SLIP_HARNESS_FAIL_R2";
const STANDARDS: [&str; 2] = ["c++17", "c++23"];
/// The shape of `wp584_steps_reach_the_spelling_every_reader_accepts`: `acme::` is ambiguous
/// at the call, so its reader accepts the second spelling.
const AMBIGUOUS: &str = "namespace legacy { int k(){return 7;} }\n\
    namespace other { namespace acme { int k(); } }\n\
    using namespace other;\n";
const CALL: &str = "int g(){return legacy::k();}\n";
const MAIN: &str = "int b(); int c();\nint main(){return g()+b()+c();}\n";
const B: &str = "namespace legacy { int one(){return 1;} }\nint b(){return legacy::one();}\n";
const C: &str = "namespace legacy { int two(){return 2;} }\nint c(){return legacy::two();}\n";
const UNITS: &[&str] = &["m.cpp", "b.cpp", "c.cpp"];

thread_local! {
    static NAMED: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// The unit that the switch names for the runs of this thread.
pub(super) fn given(command: &mut Command) {
    command.env_remove(FAIL_R2);
    if let Some(unit) = NAMED.get() {
        command.env(FAIL_R2, unit);
    }
}

/// `of`, with R2 failing for the unit `named`.
fn failing<T>(named: Option<&'static str>, of: impl FnOnce() -> T) -> T {
    NAMED.set(named);
    let out = of();
    NAMED.set(None);
    out
}

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
    summary: Value,
}

fn run(
    tag: &str,
    standard: &str,
    (main, extra): (&str, &[(&str, &str)]),
    named: Option<&'static str>,
) -> Ran {
    let root = test_root(&format!("wp1072-{tag}-{}", &standard[3..]));
    let [rounds, declared] = ["rounds", "declared"].map(|f| root.join(f).display().to_string());
    let options = [ONE_PASS, &["--rounds-dir", &rounds, "--declared", &declared]].concat();
    let (code, said, summary) =
        failing(named, || run_to_end(&root, "3", main, "", extra, (&options, standard), |_| {}));
    Ran { root, code, said, summary }
}

impl Ran {
    fn control(&self) -> &Value {
        control(&self.summary)
    }

    fn judgments(&self) -> Option<u64> {
        get_u64(self.control(), "judgments")
    }

    /// The units that a trial accepted, each with what the search knows of it at the end.
    fn standing(&self) -> Vec<&str> {
        let units = rows(self.control(), "units").iter();
        units.map(|unit| get_str(unit, "state").unwrap()).collect()
    }

    fn list(&self) -> Value {
        let text = fs::read(self.root.join("rounds/conflicts.json"));
        json::parse(&text.unwrap_or_else(|_| panic!("no list: {}", self.said))).unwrap()
    }

    /// Nothing is written, and the list has the item of `c.cpp` and no other.
    fn waits_for_c(&self) {
        let stop = get_str(&self.summary, "stop_reason");
        assert_eq!((self.code, stop), (1, Some("conflicts")), "{}", self.said);
        for file in ["final.patch", "vfs.json", "declared"] {
            assert!(!self.root.join(file).exists(), "{file}: {}", self.said);
        }
        assert_eq!(self.summary.get("overlay"), Some(&Value::Null));
        let list = self.list();
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!(what(item), ["unattributed", "no_verdict", "gap", "refused"]);
        let [reader] = strings(readers(item), "first")[..] else { panic!("{item:?}") };
        assert!(reader.ends_with("/c.cpp"), "{item:?}");
        let place = get_field(item, "place").unwrap();
        assert!(get_str(place, "file").unwrap().ends_with("c.cpp"), "{item:?}");
        let said = get_str(item, "message").unwrap();
        let sentence = "pre-image: its digests are not those of the map shard (first: declared c.cpp; 1 differ)";
        assert!(said.ends_with(sentence), "{said}");
        assert!(rows(item, "resolutions").is_empty(), "{item:?}");
        let report = get_str(item, "report").unwrap();
        assert!(report.contains("no step gives a reader its verdict"), "{report}");
        for file in ["steps.proposed", "steps.next"] {
            assert_eq!(fs::read_to_string(self.root.join("rounds").join(file)).unwrap(), "");
        }
        let counts = get_field(&list, "readers").unwrap();
        let counts = ["total", "accepted", "refused", "no_verdict"].map(|n| get_u64(counts, n));
        assert_eq!(counts, [3, 2, 0, 1].map(Some));
        // The head says so in each of the three, whatever ended the search.
        let text = fs::read_to_string(self.root.join("rounds/conflicts.txt")).unwrap();
        let head = text.split("\n\n").next().unwrap();
        assert!(head.contains("readers without a verdict: 1,"), "{text}");
        for of in [&list, self.control(), &self.summary] {
            let why = get_str(of, "why_stopped").unwrap();
            assert!(why.starts_with("readers without a verdict: 1,"), "{why}");
            assert_eq!(get_u64(of, "readers_without_a_verdict"), Some(1));
        }
    }

    /// The image is published, and its program returns what that of the sources does.
    fn published(&self, standard: &str) {
        let stop = get_str(&self.summary, "stop_reason");
        assert_eq!((self.code, stop), (0, Some("refusal_free")), "{}", self.said);
        assert_eq!(get_field(&self.summary, "why_stopped"), None);
        assert_eq!(value_of(&self.root, "src", UNITS, standard), 10);
        apply(&self.root);
        assert_eq!(value_of(&self.root, "src", UNITS, standard), 10);
        let text = fs::read_to_string(self.root.join("src/c.cpp")).unwrap();
        assert!(text.contains("namespace acme"), "{text}");
    }
}

/// The main files of the readers that hold back the last image.
fn held(ran: &Ran) -> Vec<&str> {
    let unpublished = ran.control().get("unpublished").unwrap();
    let mains = rows(unpublished, "readers").iter().map(|r| get_str(r, "main").unwrap());
    mains.map(|main| main.rsplit_once('/').unwrap().1).collect()
}

/// §1: `m.cpp` needs its second judgment, and gets it although `c.cpp` has no verdict in
/// either. Nothing is published for `c.cpp`, and its item is the only one.
#[test]
fn wp1072_the_others_are_judged_on_and_nothing_is_published() {
    let main = [AMBIGUOUS, CALL, MAIN].concat();
    let files = (&*main, &[("b.cpp", B), ("c.cpp", C)][..]);
    for standard in STANDARDS {
        let lost = run("three", standard, files, Some("c.cpp"));
        assert_eq!(lost.judgments(), Some(2), "{:?}", lost.control());
        assert_eq!(held(&lost), ["c.cpp"]);
        assert_eq!(lost.standing(), ["accepted"]);
        lost.waits_for_c();
        let whole = run("three-whole", standard, files, None);
        assert_eq!(whole.judgments(), Some(2));
        whole.published(standard);
    }
}

/// §2: the reader without a verdict reads the place too. The spelling that the others accept
/// stays in the image, and the search does not take it as confirmed.
#[test]
fn wp1072_a_place_that_the_lost_reader_reads_is_not_confirmed() {
    let header = ["#pragma once\n", AMBIGUOUS, CALL].concat();
    let header =
        header.replace("int k(){", "inline int k(){").replace("int g(){", "inline int g(){");
    let main = ["#include \"h.h\"\n", MAIN].concat();
    let c = ["#include \"h.h\"\n", C].concat();
    let files = (&*main, &[("h.h", &*header), ("b.cpp", B), ("c.cpp", &*c)][..]);
    for standard in STANDARDS {
        let lost = run("shared", standard, files, Some("c.cpp"));
        assert_eq!(lost.judgments(), Some(2), "{:?}", lost.control());
        assert_eq!(held(&lost), ["c.cpp"]);
        assert_eq!(lost.standing(), ["unconfirmed"; 2]);
        lost.waits_for_c();
        let whole = run("shared-whole", standard, files, None);
        assert_eq!((whole.judgments(), whole.standing()), (Some(2), vec!["accepted"; 2]));
        whole.published(standard);
    }
}

/// The switch does nothing without `SLIP_HARNESS=1`.
#[test]
fn wp1072_the_switch_needs_the_harness() {
    let main = [AMBIGUOUS, CALL, MAIN].concat();
    let ran = run("inert", "c++20", (&main, &[("b.cpp", B), ("c.cpp", C)]), None);
    let plan = get_str(&ran.summary, "plan").unwrap();
    let store = |args: &[&str]| {
        let mut args = os(args);
        args.extend(["--store".into(), ran.root.join("store").into()]);
        args
    };
    let parse = store(&["parse", "-j", "1", "--plan", plan]);
    assert_eq!(run_slip_env(&parse, None).0, 0);
    let overlay = get_str(&ran.summary, "overlay").unwrap();
    let mut verify = store(&["verify", "-j", "1", "--plan", plan, "--overlay", overlay]);
    verify.extend(["--declared".into(), ran.root.join("declared").into()]);
    let ask = |harness| failing(Some("c.cpp"), || run_slip_env(&verify, harness));
    let (code, out, err) = ask(None);
    assert_eq!(code, 0, "{out}\n{err}");
    let (code, out, err) = ask(Some("1"));
    assert_eq!(code, 1, "{out}\n{err}");
    assert!(format!("{out}{err}").contains("its digests are not those of the map shard"));
}
