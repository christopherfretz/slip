//! WP-1072 (`spec/landed/migrate/WP-1072.md`): a reader without a verdict is refused itself.
//! The judged control attributes what the others say as if none were missing, and publishes
//! nothing.
use super::conflict_list::{items, readers, strings, what};
use super::one_pass::ONE_PASS;
use super::unplanned_reader::{apply, value_of};
use super::wp438_judge::{run_text, run_to_end};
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
pub(super) const AMBIGUOUS: &str = "namespace legacy { int k(){return 7;} }\n\
    namespace other { namespace acme { int k(); } }\n\
    using namespace other;\n";
pub(super) const CALL: &str = "int g(){return legacy::k();}\n";
pub(super) const MAIN: &str = "int b(); int c();\nint main(){return g()+b()+c();}\n";
pub(super) const B: &str =
    "namespace legacy { int one(){return 1;} }\nint b(){return legacy::one();}\n";
pub(super) const C: &str =
    "namespace legacy { int two(){return 2;} }\nint c(){return legacy::two();}\n";
/// The one unit of a program in which every reader is lost.
const ALONE: &str = "int main(){return g();}\n";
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
pub(super) fn failing<T>(named: Option<&'static str>, of: impl FnOnce() -> T) -> T {
    NAMED.set(named);
    let out = of();
    NAMED.set(None);
    out
}

pub(super) struct Ran {
    pub root: case_scratch::Scratch,
    pub code: i32,
    pub said: String,
    pub summary: Value,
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
    pub fn control(&self) -> &Value {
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

    pub fn list(&self) -> Value {
        let text = fs::read(self.root.join("rounds/conflicts.json"));
        json::parse(&text.unwrap_or_else(|_| panic!("no list: {}", self.said))).unwrap()
    }

    /// Nothing is written, and the list has the item of `c.cpp` and no other.
    pub fn waits_for_c(&self) {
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
    pub fn published(&self, standard: &str) {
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

/// WP-1072 §2: the one reader refuses the control, which it does not parse, and is lost in the
/// trial of the second spelling. Nothing refutes that, so the edit is `unconfirmed` and not
/// `declined`. No reader is left that could see the two names of the image, so each is an item
/// too, beside that of the reader: that is as it was before WP-1072. No `stay` is proposed
/// from a place that nobody saw (WP-1083).
#[test]
fn wp1083_a_refusing_reader_that_is_lost_in_the_trial_leaves_it_unconfirmed() {
    let main = [AMBIGUOUS, CALL, ALONE].concat();
    let ran = run("alone", "c++17", (&main, &[]), Some("m.cpp"));
    let stop = get_str(&ran.summary, "stop_reason");
    assert_eq!((ran.code, stop), (1, Some("conflicts")), "{}", ran.said);
    for file in ["final.patch", "vfs.json", "declared"] {
        assert!(!ran.root.join(file).exists(), "{file}: {}", ran.said);
    }
    assert_eq!((ran.judgments(), ran.standing()), (Some(2), vec!["unconfirmed"]));
    let [unit] = rows(ran.control(), "units") else { panic!("{:?}", ran.control()) };
    let history = rows(unit, "history").iter().map(|step| get_str(step, "state").unwrap());
    assert_eq!(history.collect::<Vec<_>>(), ["proposed", "in_trial", "unconfirmed"]);

    let list = ran.list();
    let [gap, unseen @ ..] = items(&list) else { panic!("{list:?}") };
    assert_eq!(what(gap), ["unattributed", "no_verdict", "gap", "refused"]);
    let [call, main] = unseen else { panic!("{list:?}") };
    for (item, line) in [(call, 4), (main, 5)] {
        assert_eq!(what(item), ["proof", "spelling", "gap", "refused"]);
        assert_eq!(get_str(item, "message"), Some("spelling: unseen"));
        assert_eq!(get_u64(readers(item), "count"), Some(0));
        assert_eq!(get_u64(get_field(item, "place").unwrap(), "line"), Some(line));
        assert!(rows(item, "resolutions").is_empty(), "{item:?}");
        // WP-1084 §4.
        assert_eq!(get_str(item, "step"), Some("none, a gap of the tool (no verdict)"));
    }
    // The control had a verdict: its reader refuted the first spelling.
    let [tried] = rows(call, "tried") else { panic!("{call:?}") };
    assert_eq!(strings(tried, "refuted_by"), ["sema_ambiguous_reference"]);
    for file in ["steps.proposed", "steps.next"] {
        assert_eq!(fs::read_to_string(ran.root.join("rounds").join(file)).unwrap(), "");
    }
}

/// WP-1072 §3: the head of the list says why the search stopped also where a line of the steps
/// file cannot be applied, which ends the run without a summary.
#[test]
fn wp1083_the_head_says_so_beside_a_line_that_cannot_be_applied() {
    let main = [AMBIGUOUS, CALL, MAIN].concat();
    let root = test_root("wp1083-stale-line");
    let rounds = root.join("rounds");
    let options = [ONE_PASS, &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let steps = "waive 0123456789abcdef 01234567 \"no such item\"\n";
    let extra = [("b.cpp", B), ("c.cpp", C)];
    let (code, said) = failing(Some("c.cpp"), || {
        run_text(&root, "3", &main, steps, &extra, (&options, "c++17"), |_| {})
    });
    assert_eq!(code, 3, "{said}");
    assert!(said.contains("stale: the list has no such item; nothing is published"), "{said}");
    assert!(!root.join("final.patch").exists(), "{said}");
    let list = json::parse(&fs::read(rounds.join("conflicts.json")).unwrap()).unwrap();
    let why = "readers without a verdict: 1, and nothing is published while there is one (each \
               has an item); no other reader rejects the image";
    assert_eq!(get_str(&list, "why_stopped"), Some(why));
    assert_eq!(get_u64(&list, "readers_without_a_verdict"), Some(1));
    let text = fs::read_to_string(rounds.join("conflicts.txt")).unwrap();
    let head = text.split("\n\n").next().unwrap();
    assert!(head.contains(&format!("why the search stopped: {why}")), "{text}");
}
