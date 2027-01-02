//! WP-1007 (`spec/landed/migrate/WP-1007.md`): whatever the extract refuses a translation
//! unit for, the unit is an item of the list, and every other reader is judged.
use super::conflict_list::{at, entities, id, items, readers, what};
use super::emitted_images::{clang, gccs};
use super::equal_undecided::{Case, moved};
use super::plan_gaps::{ENGINE, FINE, REFUSED, Ran, TAKEN, count, file, run};
use super::wp438_judge::run_text;
use super::wp463_ladders::rows;
use super::*;

const STANDARD: &str = "gnu++23";
/// The argument names an overloaded member function, so a compiler searches the namespace
/// of its class, which the front end does not. The function there has the same name.
const UNSEARCHED: &str = "namespace legacy { struct Node { void f() {} void f() const {} }; struct Old {}; }\n\
    namespace legacy { int check(int); }\n\
    template<class T> int check(void (T::*)()) { return 7; }\n\
    int main() { return check(&legacy::Node::f); }\n";
const SAID: &str = "lookup_unknown: check<legacy::Node>(void (legacy::Node::*)()) has an \
    argument-dependent lookup that is not whole (not-searched; `spec/migrate.md` §2.2, kind 7)";
const BY_HAND: &str = "no step lifts a plan gap: qualify the name at the item's place by hand, as in \
    `::f(x)`, then run again; report it with the item's words";
const UNCHECKED: &str = "the lines of the steps file could not be checked for this reader";
const UNLISTED: [&str; 2] = ["--placement-assumptions", "--unlisted-readonly"];

fn wp1007(name: &str, steps: &str, files: &[(&str, &str)], more: &[&str]) -> Ran {
    run(&format!("wp1007-{name}"), STANDARD, steps, files, more)
}

/// The one item for [`UNSEARCHED`], which is `m.cpp`.
fn unsearched(list: &Value) -> &Value {
    let gaps: Vec<_> = items(list).iter().filter(|i| get_str(i, "class") == Some("plan")).collect();
    let [gap] = gaps[..] else { panic!("{list:?}") };
    assert_eq!(what(gap), ["plan", "lookup_unknown", "gap", "refused"]);
    assert_eq!(at(gap), ("m.cpp", 4, 21));
    assert_eq!(get_str(gap, "message"), Some(SAID));
    assert_eq!(get_u64(gap, "file_readers"), Some(1));
    assert_eq!(get_u64(readers(gap), "count"), Some(1));
    assert!(rows(gap, "resolutions").is_empty() && rows(gap, "tried").is_empty(), "{gap:?}");
    gap
}

/// The end of a run that writes neither a list nor a summary.
fn wrong_steps(name: &str, steps: &str, files: &[(&str, &str)]) -> String {
    let root = test_root(&format!("wp1007-{name}"));
    let dir = root.join("rounds").display().to_string();
    let options = [ENGINE, &["--rounds-dir", &dir]].concat();
    let [(_, main), rest @ ..] = files else { panic!("no file") };
    let (code, said) = run_text(&root, "40", main, steps, rest, (&options, STANDARD), |_| ());
    assert_eq!(code, 3, "{said}");
    assert!(!root.join("rounds/conflicts.json").exists(), "{said}");
    said
}

/// §3: the item has the word of the refusal, its words and the place of the call.
#[test]
fn wp1007_a_lookup_that_is_not_whole_is_an_item_with_the_place_of_the_call() {
    let ran = wp1007("alone", "", &[("m.cpp", UNSEARCHED)], &[]);
    let list = ran.writes_nothing(1);
    assert_eq!((count(&list, "total"), count(&list, "accepted")), (1, 0), "{list:?}");
    let gap = unsearched(&list);
    assert_eq!(items(&list).len(), 1, "{list:?}");
    assert!(get_field(gap, "steps_file").is_none(), "{gap:?}");
    let report = get_str(gap, "report").unwrap();
    let text = fs::read_to_string(ran.root.join("rounds/conflicts.txt")).unwrap();
    for said in [report, &text] {
        assert!(said.contains(SAID), "{said}");
        assert!(said.contains("m.cpp:4:21\n"), "{said}");
        assert!(said.contains(BY_HAND), "{said}");
        assert!(!said.contains("refused unit"), "{said}");
    }
}

/// §2: the other readers are judged. One moves, and one has a cause of its own.
#[test]
fn wp1007_the_other_readers_are_judged_beside_a_refused_one() {
    let files = [("m.cpp", UNSEARCHED), ("b.cpp", FINE), ("c.cpp", TAKEN)];
    let list = wp1007("beside", "", &files, &[]).writes_nothing(1);
    assert_eq!((count(&list, "total"), count(&list, "accepted")), (3, 1), "{list:?}");
    unsearched(&list);
    let others = items(&list).iter().filter(|i| get_str(i, "class") != Some("plan"));
    let others: Vec<_> = others.collect();
    let [taken] = others[..] else { panic!("{list:?}") };
    assert_eq!(what(taken)[..2], ["collision/declaration", "sema_redefinition"]);
    assert_eq!((file(taken), entities(taken)[0]), ("c.cpp", ["legacy::T", "subject", "moves"]));
}

/// §4: what a line of the steps file is about can be in the refused unit alone. The run goes
/// on, no line is said to be checked, and the item tells it.
#[test]
fn wp1007_a_line_about_what_only_a_refused_reader_has_does_not_end_the_run() {
    let waive = format!("waive {} {} \"seen\"\n", "0".repeat(16), "0".repeat(16));
    for (name, steps) in [
        ("rename", "rename legacy::Old Renamed class\n"),
        ("stay", "stay legacy::Old\n"),
        ("waive", &waive),
    ] {
        for (beside, files) in [
            ("alone", &[("m.cpp", UNSEARCHED)][..]),
            ("beside", &[("m.cpp", UNSEARCHED), ("b.cpp", FINE)]),
        ] {
            // The lines `waive` are for an image, and here is none.
            if (name, beside) == ("waive", "alone") {
                continue;
            }
            let ran = wp1007(&format!("line-{name}-{beside}"), steps, files, &[]);
            let list = ran.writes_nothing(1);
            let accepted = files.len() as u64 - 1;
            assert_eq!(count(&list, "accepted"), accepted, "{name} {beside}: {list:?}");
            let gap = unsearched(&list);
            assert_eq!(get_str(gap, "steps_file"), Some(UNCHECKED), "{name} {beside}");
            let text = fs::read_to_string(ran.root.join("rounds/conflicts.txt")).unwrap();
            assert!(text.contains(UNCHECKED), "{name} {beside}: {text}");
            assert!(!ran.said.contains("checked: rename"), "{name} {beside}: {}", ran.said);
            assert!(get_field(&ran.summary, "renames_checked").is_none(), "{name} {beside}");
        }
    }
    // A line that binds is no reason to say so.
    let files = [("m.cpp", UNSEARCHED), ("b.cpp", FINE)];
    let list = wp1007("line-bound", "stay legacy::one\n", &files, &[]).writes_nothing(1);
    assert!(get_field(unsearched(&list), "steps_file").is_none(), "{list:?}");
}

/// §4: what a refused unit reads is not recorded, so an owned file can seem to be read by none.
/// The run says so and goes on. Without a refused unit it ends (`closure_gap`).
#[test]
fn wp1007_a_file_that_only_a_refused_reader_reads_does_not_end_the_run() {
    let main = format!("#include \"part.cc\"\n{UNSEARCHED}");
    let files = [("m.cpp", &*main), ("part.cc", "int part();\n"), ("b.cpp", FINE)];
    let ran = wp1007("closure", "", &files, &[]);
    assert!(ran.said.contains("closure_gap: 1 owned file(s) read by no unit"), "{}", ran.said);
    let list = ran.writes_nothing(1);
    assert_eq!((count(&list, "total"), count(&list, "accepted")), (2, 1), "{list:?}");
    let [gap] = items(&list) else { panic!("{list:?}") };
    assert_eq!((what(gap)[1], at(gap)), ("lookup_unknown", ("m.cpp", 5, 21)));
    // A run that lists nothing ends with it as before.
    let unlisted = [&UNLISTED[..], &["--site-ladders"]].concat();
    let root = test_root("wp1007-closure-not-judged");
    let (code, said) = run_text(&root, "40", &main, "", &files[1..], (&unlisted, STANDARD), |_| ());
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("closure_gap: 1 owned file(s) read by no unit"), "{said}");
    assert!(!said.contains("fold_error"), "{said}");
}

/// §4: a line that is wrong whatever the refused unit has ends the run as before.
#[test]
fn wp1007_a_line_that_is_wrong_in_itself_ends_the_run() {
    let said = wrong_steps("absent", "rename legacy::Nothing Other class\n", &[("m.cpp", FINE)]);
    assert!(said.contains("not applied: there is no `legacy::Other`"), "{said}");
    let files = [("m.cpp", UNSEARCHED), ("b.cpp", FINE)];
    let said = wrong_steps("undone", "rename legacy::one uno function\n", &files);
    assert!(said.contains("not applied: `legacy::one` is still there"), "{said}");
    let said = wrong_steps("elsewhere", "rename other::one uno function\n", &files);
    assert!(said.contains("is not in the namespace of `--from`"), "{said}");
}

/// §3: the item of `unit_unknown` is that of WP-992 and WP-999, field by field, with the
/// field `all_readers` of WP-945 §3.
#[test]
fn wp1007_an_item_of_unit_unknown_is_as_it_was() {
    let ran = wp1007("unplaced", "", &[("m.cpp", REFUSED), ("b.cpp", FINE)], &[]);
    let list = ran.writes_nothing(1);
    let [gap] = items(&list) else { panic!("{list:?}") };
    let main = ran.root.join("src/m.cpp").canonicalize().unwrap();
    let said = json::write_pretty(gap).unwrap();
    let said = said.replace(main.to_str().unwrap(), "MAIN").replace(id(gap), "ID");
    let said = said.replace(get_str(gap, "evidence").unwrap(), "EVIDENCE");
    let want = include_str!("refused_units/unit_unknown.json");
    assert_eq!(said.trim_end(), want.trim_end());
}

/// §5: a run that lists nothing ends as before, and says no more than before.
#[test]
fn wp1007_a_run_without_a_list_ends_as_before() {
    let root = test_root("wp1007-not-judged");
    let end = |tag: &str, more: &[&str]| {
        let root = root.join(tag);
        fs::create_dir_all(&root).unwrap();
        let options = [&UNLISTED[..], more].concat();
        let (code, said) = run_text(&root, "40", UNSEARCHED, "", &[], (&options, STANDARD), |_| ());
        assert_eq!(code, 1, "{tag}: {said}");
        assert!(said.contains("(fold_error), plan refused"), "{tag}: {said}");
        assert!(said.contains(&format!("has errors: {SAID}\n")), "{tag}: {said}");
        assert!(!said.contains("plan gaps") && !said.contains("refused unit"), "{tag}: {said}");
    };
    end("ladders", &["--site-ladders"]);
    end("back-out", &["--judged-control", "--back-out"]);
}

/// §3: what the item says lifts it. The program moves, and has its value.
#[test]
fn wp1007_the_hand_edit_that_the_item_names_lifts_it() {
    let edited = UNSEARCHED.replace("return check(", "return ::check(");
    let case = Case::new("wp1007-edited", &[("m.cpp", &edited)]);
    for compiler in gccs("a lookup that needs no search").iter().chain(&[clang()]) {
        let ran = case.run(compiler, STANDARD, ENGINE);
        moved(&ran, compiler, STANDARD, [7, 7]);
        assert!(get_field(&ran.summary, "plan_gaps").is_none(), "{}", ran.at);
    }
}
