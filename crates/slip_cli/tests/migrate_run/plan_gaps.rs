//! WP-992 (`spec/landed/migrate/WP-992.md`): a unit that the survey or the fold cannot
//! place is an item of the list. Every other reader is judged, and nothing is published.
use super::conflict_list::{at, entities, id, items, readers, strings, what};
use super::openings_not_written::TWO_OPENINGS;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::{report, rows};
use super::*;
use std::collections::BTreeSet;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
/// The one pass that the digest judges, with what these programs need.
pub(super) const ENGINE: &[&str] = &[
    "--placement-assumptions",
    "--judged-control",
    "--outcome-digest",
    "only",
    "--unlisted-readonly",
];
/// The same with the comparison of the compiled code as the judge.
const COMPARED: &[&str] = &["--placement-assumptions", "--judged-control", "--unlisted-readonly"];

/// Only the friend line declares the function. It has C linkage and is used, so until
/// WP-1075 its class stayed, and the fold was given the class without its file: the gap of
/// these tests. Nothing defines the function: the program compiles, and does not link.
const UNPLACED: &str = "namespace legacy::proj {\n\
    namespace { extern \"C\" { struct A { int v; friend int ext_get_(A *); }; } }\n\
    int run() { A a{0}; return ext_get_(&a); }\n}\n\
    int main() { return legacy::proj::run(); }\n";
/// The extract refuses the whole file: the front end does not say where the symbol of a
/// GNU inline function comes from.
pub(super) const GNU: &str = "namespace legacy::proj {\n\
    extern inline __attribute__((gnu_inline)) int gi() { return 1; }\n}\n";
const GNU_NAME: &str = "legacy::proj::gi()";
/// The example of these tests until WP-991 gave the function of the unnamed namespace one
/// unit with its other declaration.
const PLACED: &str = "namespace legacy::proj {\n\
    namespace { extern \"C\" { int ext_count_(); } int use() { return ext_count_(); } }\n\
    int run() { return use(); }\n}\n\
    extern \"C\" int ext_count_() { return 0; }\n\
    int main() { return legacy::proj::run(); }\n";
/// The elaborated type declares `legacy::Y` in a class body outside the namespace, and
/// the extract refuses the whole file (`wp652_placed_class`).
pub(super) const REFUSED: &str = "namespace legacy { struct A { struct N; }; }\n\
    struct legacy::A::N { struct Y *p; int k; };\n\
    namespace legacy { inline int f() { A::N n{}; return n.p ? 1 : 4; } }\n\
    int g() { return legacy::f(); }\n";
/// Nothing speaks against it.
pub(super) const FINE: &str =
    "namespace legacy { int one() { return 1; } int two() { return one() + 1; } }\n";
/// Refused for a reason of its own: the destination has the class.
pub(super) const TAKEN: &str = "namespace acme { struct T { int v; }; }\n\
    namespace legacy { struct T {}; T t; }\n";
const MAIN: &str = "int main() { return 0; }\n";

pub(super) struct Ran {
    pub root: case_scratch::Scratch,
    pub code: i32,
    pub said: String,
    pub summary: Value,
}

pub(super) fn run(
    name: &str,
    standard: &str,
    policy: &str,
    files: &[(&str, &str)],
    more: &[&str],
) -> Ran {
    run_after(name, standard, policy, files, more, |_| ())
}

/// `configure` can change the compile database before the run.
pub(super) fn run_after(
    name: &str,
    standard: &str,
    policy: &str,
    files: &[(&str, &str)],
    more: &[&str],
    configure: impl FnOnce(&Path),
) -> Ran {
    run_by(ENGINE, name, standard, policy, files, more, configure)
}

/// [`run`] with [`COMPARED`].
fn run_compared(
    name: &str,
    standard: &str,
    policy: &str,
    files: &[(&str, &str)],
    more: &[&str],
) -> Ran {
    run_by(COMPARED, name, standard, policy, files, more, |_| ())
}

fn run_by(
    engine: &[&str],
    name: &str,
    standard: &str,
    policy: &str,
    files: &[(&str, &str)],
    more: &[&str],
    configure: impl FnOnce(&Path),
) -> Ran {
    let root = test_root(&format!("wp992-{name}-{}", &standard[3..]));
    let [rounds, declared] = ["rounds", "declared"].map(|f| root.join(f).display().to_string());
    let own = ["--rounds-dir", &rounds, "--declared", &declared];
    // The readers have the path of this run.
    let src = root.join("src").display().to_string();
    let more: Vec<_> = more.iter().map(|option| option.replace("SRC", &src)).collect();
    let more = more.iter().map(String::as_str);
    let options: Vec<_> = engine.iter().chain(&own).copied().chain(more).collect();
    let [(_, main), rest @ ..] = files else { panic!("no file") };
    let (code, said, summary) =
        run_to_end(&root, "40", main, policy, rest, (&options, standard), configure);
    for (file, text) in [&[("m.cpp", *main)], rest].concat() {
        assert_eq!(fs::read_to_string(root.join("src").join(file)).unwrap(), text, "{name}");
    }
    Ran { root, code, said, summary }
}

impl Ran {
    pub fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    pub fn list(&self) -> Value {
        let text = fs::read(self.root.join("rounds/conflicts.json"));
        json::parse(&text.unwrap_or_else(|_| panic!("no list: {}", self.said))).unwrap()
    }

    /// Exit 1 with the list, `n` units without a plan, and no output file.
    pub fn writes_nothing(&self, n: u64) -> Value {
        assert_eq!((self.code, self.stop()), (1, "conflicts"), "{}", self.said);
        let first =
            format!("plan gaps {n}: nothing can be published: {n} unit(s) could not be planned\n");
        assert!(self.said.starts_with(&first), "{}", self.said);
        assert_eq!(get_u64(&self.summary, "plan_gaps"), Some(n));
        for file in ["final.patch", "vfs.json", "declared"] {
            assert!(!self.root.join(file).exists(), "{file}: {}", self.said);
        }
        let list = self.list();
        assert_eq!(get_u64(get_field(&list, "classes").unwrap(), "plan"), Some(n));
        let plans = items(&list).iter().filter(|i| get_str(i, "class") == Some("plan"));
        assert_eq!(plans.count() as u64, n, "{list:?}");
        list
    }
}

/// What an item of a plan gap says in place of a step (WP-999).
const NO_STEP: &str = "no step lifts a plan gap: it is a defect of the tool; \
                       report it with the unit's name and the item's place";

impl Ran {
    /// WP-992 §3: the item has no step, and its report and the text say so.
    fn says_no_step(&self, gap: &Value) {
        assert!(rows(gap, "resolutions").is_empty(), "{gap:?}");
        assert_eq!(get_str(gap, "report").unwrap().lines().last(), Some(NO_STEP), "{gap:?}");
        let text = fs::read_to_string(self.root.join("rounds/conflicts.txt")).unwrap();
        let item = text.split("\n\n").find(|item| item.starts_with(id(gap))).unwrap();
        assert!(item.lines().any(|line| line.trim() == NO_STEP), "{text}");
        assert!(!item.lines().any(|line| line.trim().starts_with('>')), "{text}");
    }

    /// The same, where the list has no other item: no line is proposed.
    fn proposes_nothing(&self, gap: &Value) {
        self.says_no_step(gap);
        for file in ["steps.proposed", "steps.next"] {
            assert_eq!(fs::read_to_string(self.root.join("rounds").join(file)).unwrap(), "");
        }
    }
}

fn gap_of(list: &Value) -> &Value {
    let gaps: Vec<_> = items(list).iter().filter(|i| get_str(i, "class") == Some("plan")).collect();
    let [gap] = gaps[..] else { panic!("{list:?}") };
    assert_eq!(what(gap), ["plan", "unit_unknown", "gap", "refused"]);
    gap
}

/// The gap is that of [`GNU`] in `of`.
fn is_gnu(gap: &Value, of: &str) {
    let said = get_str(gap, "message").unwrap();
    let why = format!("unit_unknown: kiln/emission: gnu_inline: {GNU_NAME} under --from ");
    assert!(said.starts_with(&why), "{said}");
    assert_eq!((file(gap), get_u64(gap, "file_readers")), (of, Some(1)), "{gap:?}");
}

pub(super) fn count(list: &Value, what: &str) -> u64 {
    get_u64(get_field(list, "readers").unwrap(), what).unwrap()
}

pub(super) fn file(item: &Value) -> &str {
    get_str(get_field(item, "place").unwrap(), "file").unwrap().rsplit('/').next().unwrap()
}

/// WP-1075: the class was a stayer without a place, which the fold refused. The C function
/// does not hold it now, so it moves, and the function with it.
#[test]
fn wp992_a_class_with_a_c_friend_in_an_unnamed_namespace_is_no_plan_gap() {
    for standard in STANDARDS {
        let ran = run("stayer", standard, "", &[("m.cpp", UNPLACED), ("b.cpp", FINE)], &[]);
        assert_eq!((ran.code, ran.stop()), (0, "refusal_free"), "{}", ran.said);
        assert!(!ran.said.contains("plan gaps"), "{}", ran.said);
        assert!(get_field(&ran.summary, "plan_gaps").is_none());
        let patch = fs::read_to_string(ran.root.join("final.patch")).unwrap();
        assert!(patch.contains("+namespace acme::proj {"), "{patch}");
        assert!(!patch.contains("+namespace legacy") && !patch.contains("+int run()"), "{patch}");
    }
}

/// The other reader is judged, the item names the unit in its words, and it has no step.
#[test]
fn wp992_a_unit_that_the_front_end_cannot_say_enough_of_is_an_item() {
    for standard in STANDARDS {
        let ran = run("gnu", standard, "", &[("m.cpp", GNU), ("b.cpp", FINE)], &[]);
        let list = ran.writes_nothing(1);
        assert_eq!((count(&list, "total"), count(&list, "accepted")), (2, 1), "{list:?}");
        let gap = gap_of(&list);
        assert_eq!(items(&list).len(), 1, "{list:?}");
        is_gnu(gap, "m.cpp");
        ran.proposes_nothing(gap);
    }
}

/// WP-999: no step lifts a plan gap, so none is proposed. A `stay` of the unit, written by
/// hand, leaves the gap and the other reader as they are.
#[test]
fn wp999_a_stay_line_by_hand_does_not_lift_a_plan_gap() {
    for standard in STANDARDS {
        let files = [("m.cpp", GNU), ("b.cpp", FINE)];
        let policy = format!("stay {GNU_NAME}\n");
        let ran = run("gnu-stays", standard, &policy, &files, &[]);
        let list = ran.writes_nothing(1);
        let gap = gap_of(&list);
        is_gnu(gap, "m.cpp");
        ran.says_no_step(gap);
        let counts = ["total", "accepted", "not_parsed"].map(|what| count(&list, what));
        assert_eq!(counts, [2, 1, 0], "{list:?}");
        assert_eq!(items(&list).len(), 1, "{list:?}");
        // Nothing is proposed, and the next policy is the one that was given.
        let steps = |file| fs::read_to_string(ran.root.join("rounds").join(file)).unwrap();
        assert_eq!(steps("steps.proposed"), "");
        assert_eq!(steps("steps.next"), policy);
    }
}

/// WP-991: the function with C linkage that an unnamed namespace declares was such a unit.
/// It has a place now, and the run publishes. Since WP-1075 the function moves, and its call
/// keeps its text.
#[test]
fn wp992_a_c_function_of_an_unnamed_namespace_is_no_plan_gap() {
    for standard in STANDARDS {
        let ran = run("placed", standard, "", &[("m.cpp", PLACED)], &[]);
        assert_eq!((ran.code, ran.stop()), (0, "refusal_free"), "{}", ran.said);
        assert!(!ran.said.contains("plan gaps"), "{}", ran.said);
        assert!(get_field(&ran.summary, "plan_gaps").is_none());
        assert!(!ran.root.join("rounds/conflicts.json").exists(), "{}", ran.said);
        let patch = fs::read_to_string(ran.root.join("final.patch")).unwrap();
        assert!(patch.contains("+namespace acme::proj {"), "{patch}");
        assert!(!patch.contains("::ext_count_"), "{patch}");
        // The function and its caller are in `acme`, and each name keeps its text.
        unplanned_reader::apply(&ran.root);
        let tree = fs::read_to_string(ran.root.join("src/m.cpp")).unwrap();
        assert_eq!(tree, PLACED.replace("legacy", "acme"), "{}", ran.said);
    }
}

#[test]
fn wp992_a_reader_that_the_extract_refuses_is_an_item_and_the_others_are_judged() {
    for standard in STANDARDS {
        let files = [("m.cpp", MAIN), ("a.cpp", REFUSED), ("b.cpp", FINE)];
        let ran = run("refused", standard, "", &files, &[]);
        let list = ran.writes_nothing(1);
        assert_eq!((count(&list, "total"), count(&list, "accepted")), (3, 2), "{list:?}");
        let gap = gap_of(&list);
        assert_eq!(items(&list).len(), 1, "{list:?}");
        let said = get_str(gap, "message").unwrap();
        let why = "unit_unknown: unit legacy::Y under --from is declared in owned file a.cpp ";
        assert!(said.starts_with(why), "{said}");
        assert_eq!((file(gap), get_u64(gap, "file_readers")), ("a.cpp", Some(1)));
        let [first] = strings(readers(gap), "first")[..] else { panic!("{gap:?}") };
        assert!(first.ends_with("/a.cpp"), "{first}");
        ran.proposes_nothing(gap);
        let report = get_str(gap, "report").unwrap();
        let place = report.lines().find_map(|line| line.strip_prefix("place: "));
        assert!(place.is_some_and(|file| file.ends_with("a.cpp")), "{report}");
        assert!(report.contains("\nsaid: unit_unknown: unit legacy::Y "), "{report}");
    }
}

/// Two commands compile one file, and the extract refuses it for each. Both are items,
/// also if the same is said of them. Commands that differ in their output alone are one reader.
#[test]
fn wp992_a_file_that_two_commands_compile_is_an_item_for_each() {
    let other = REFUSED.replace("Y *p", "ZZ *p").replace("int g()", "int gx()");
    let twice = format!("#ifdef X\n{other}#else\n{REFUSED}#endif\n");
    let files = [("m.cpp", MAIN), ("a.cpp", &*twice), ("b.cpp", FINE)];
    for standard in STANDARDS {
        for (name, more, said) in [
            ("apart", "\"-DX\", \"-o\", \"a2.o\"", &["legacy::Y", "legacy::ZZ"][..]),
            ("same", "\"-DOTHER\", \"-o\", \"a2.o\"", &["legacy::Y"; 2]),
            ("output", "\"-o\", \"a2.o\"", &["legacy::Y"]),
        ] {
            let ran = run_after(&format!("twice-{name}"), standard, "", &files, &[], |db| {
                let commands = fs::read_to_string(db).unwrap();
                let one = commands.lines().find(|line| line.contains("a.cpp")).unwrap();
                let one = one.trim_end_matches(',');
                let again = one.replace("\"-c\"", &format!("{more}, \"-c\""));
                fs::write(db, commands.replace(one, &format!("{one},\n{again}"))).unwrap();
            });
            let n = said.len() as u64;
            let list = ran.writes_nothing(n);
            assert_eq!((count(&list, "total"), count(&list, "accepted")), (n + 2, 2), "{list:?}");
            assert_eq!(
                (items(&list).len(), get_u64(&list, "gap")),
                (said.len(), Some(n)),
                "{name}"
            );
            let ids: BTreeSet<_> = items(&list).iter().map(id).collect();
            assert_eq!(ids.len(), said.len(), "{name}");
            let words = items(&list).iter().map(|gap| {
                assert_eq!((file(gap), get_u64(readers(gap), "count")), ("a.cpp", Some(1)));
                let words = get_str(gap, "message").unwrap().strip_prefix("unit_unknown: unit ");
                words.unwrap().split(' ').next().unwrap()
            });
            let mut words: Vec<_> = words.collect();
            words.sort_unstable();
            assert_eq!(words, said, "{name}");
        }
    }
}

/// With no other reader there is nothing to edit, and the item is listed all the same.
#[test]
fn wp992_a_reader_that_is_refused_alone_is_listed() {
    for standard in STANDARDS {
        let ran = run("only", standard, "", &[("m.cpp", REFUSED)], &[]);
        let list = ran.writes_nothing(1);
        assert_eq!((count(&list, "total"), count(&list, "accepted")), (1, 0), "{list:?}");
        assert_eq!((file(gap_of(&list)), items(&list).len()), ("m.cpp", 1), "{list:?}");
    }
}

/// The purpose of the list: one run shows both.
#[test]
fn wp992_a_plan_gap_and_a_cause_of_another_reader_are_in_one_list() {
    for standard in STANDARDS {
        for (name, unit) in [("gnu", GNU), ("refused", REFUSED)] {
            let files = [("m.cpp", unit), ("c.cpp", TAKEN)];
            let ran = run(&format!("two-{name}"), standard, "", &files, &[]);
            let list = ran.writes_nothing(1);
            let gap = gap_of(&list);
            match name {
                "gnu" => is_gnu(gap, "m.cpp"),
                _ => assert_eq!(file(gap), "m.cpp", "{name}: {list:?}"),
            }
            let others: Vec<_> =
                items(&list).iter().filter(|i| get_str(i, "class") != Some("plan")).collect();
            let [taken] = others[..] else { panic!("{name}: {list:?}") };
            assert_eq!(what(taken)[..2], ["collision/declaration", "sema_redefinition"], "{name}");
            assert_eq!(
                (file(taken), entities(taken)[0]),
                ("c.cpp", ["legacy::T", "subject", "moves"])
            );
        }
        // Without the unit the other cause is an item as before, and nothing is counted.
        let ran = run("alone", standard, "", &[("m.cpp", TAKEN)], &[]);
        assert_eq!((ran.code, ran.stop()), (1, "conflicts"), "{}", ran.said);
        assert!(!ran.said.contains("plan gaps"), "{}", ran.said);
        assert!(get_field(&ran.summary, "plan_gaps").is_none());
        assert!(get_field(get_field(&ran.list(), "classes").unwrap(), "plan").is_none());
        // The image that looks past it is accepted, and the record says so as before.
        let round = fs::read(ran.root.join("rounds/round-1.json")).unwrap();
        let round = json::parse(&round).unwrap();
        let ladders = get_field(&round, "site_ladders").unwrap();
        let past = rows(get_field(ladders, "judged_control").unwrap(), "look_past");
        assert_eq!(
            past.iter().map(|p| get_str(p, "stop")).collect::<Vec<_>>(),
            [Some("published")]
        );
    }
}

/// WP-980 and this rule both hold back an image that each reader with a plan accepts. Each
/// has its item, and the end is that of a plan with a gap.
#[test]
fn wp992_a_plan_gap_and_an_opening_that_is_not_written_are_in_one_list() {
    let user = "namespace legacy { void f(); }\nint user() { legacy::f(); return 0; }\n";
    let files = [("m.cpp", GNU), ("o.cpp", TWO_OPENINGS), ("b.cpp", user)];
    let readers = files.map(|(file, _)| format!("--publish-unconfirmed=SRC/{file}"));
    let readers = readers.each_ref().map(|option| &**option);
    for standard in STANDARDS {
        for (name, more) in [("none", &[][..]), ("unconfirmed", &readers)] {
            let ran = run(&format!("opening-{name}"), standard, "", &files, more);
            let list = ran.writes_nothing(1);
            assert_eq!((count(&list, "total"), count(&list, "accepted")), (3, 2), "{list:?}");
            is_gnu(gap_of(&list), "m.cpp");
            assert_eq!(items(&list).len(), 2, "{list:?}");
            let opening = items(&list).iter().find(|i| get_str(i, "class") != Some("plan"));
            let opening = opening.unwrap();
            assert_eq!(what(opening), ["spelling", "opening_not_written", "gap", "refused"]);
            assert_eq!(at(opening), ("o.cpp", 3, 1));
            assert_eq!(entities(opening), [["legacy::f()", "subject", "stays"]]);
            let classes = get_field(&list, "classes").unwrap();
            let counts = [get_u64(classes, "spelling"), get_u64(&list, "gap")];
            assert_eq!(counts, [Some(1), Some(2)]);
            assert_eq!(get_u64(&ran.summary, "openings_not_written"), Some(1));
            let control = get_field(report(&ran.summary), "judged_control").unwrap();
            // The reader without a plan refuses.
            assert_eq!(get_str(control, "stop"), Some("rejected"), "{name}");
        }
    }
}

/// The reader with a plan accepts the image, and no option publishes it.
#[test]
fn wp992_no_option_publishes_a_plan_with_a_gap() {
    let has_the_gap = |ran: &Ran, options: &str| {
        let list = ran.writes_nothing(1);
        is_gnu(gap_of(&list), "m.cpp");
        assert_eq!(count(&list, "accepted"), 1, "{options}: {list:?}");
    };
    let (main, other) = ("--publish-unconfirmed=SRC/m.cpp", "--publish-unconfirmed=SRC/b.cpp");
    let command = oracle::oracle().as_command_word();
    let compiler = format!("--allow-not-compiled={}", command.display());
    let files = [("m.cpp", GNU), ("b.cpp", FINE)];
    for more in [
        &[main, other][..],
        &[main, other, &*compiler],
        &["--no-old-spelling-aliases"],
        &["--look-past", "0"],
    ] {
        let ran = run("option", "c++17", "", &files, more);
        has_the_gap(&ran, &format!("{more:?}"));
    }
    // `--records-only` is no option of a run that the digest judges.
    let ran = run_compared("option", "c++17", "", &files, &["--records-only"]);
    has_the_gap(&ran, "--records-only");
}

/// A run that has no list ends as before.
#[test]
fn wp992_other_ends_of_the_fold_are_not_items() {
    for (name, more) in [("back-out", &["--back-out"][..]), ("passes", &["--passes", "2"])] {
        // With `--back-out` the run is no one pass.
        let run = if name == "back-out" { run_compared } else { run };
        let ran = run(name, "c++17", "", &[("m.cpp", GNU)], more);
        assert_eq!((ran.code, ran.stop()), (1, "fold_error"), "{name}: {}", ran.said);
    }
}

/// WP-1028: a unit that does not parse is a gap beside a unit that has no plan.
#[test]
fn wp1028_a_unit_without_a_plan_and_one_that_does_not_parse_are_two_items() {
    let broken = "namespace legacy { int one() { return nowhere; } }\n";
    let ran = run("broken", "c++17", "", &[("m.cpp", GNU), ("b.cpp", broken)], &[]);
    let list = ran.writes_nothing(2);
    assert_eq!((count(&list, "total"), count(&list, "accepted")), (2, 0), "{list:?}");
    assert_eq!(get_u64(&ran.summary, "units_not_parsed"), Some(1));
    let mut kinds: Vec<_> = items(&list).iter().map(|gap| what(gap)[1]).collect();
    kinds.sort_unstable();
    assert_eq!(kinds, ["unit_not_parsed", "unit_unknown"]);
}
