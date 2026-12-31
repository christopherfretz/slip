//! WP-1028 (`spec/landed/migrate/WP-1028.md`): a unit that the front end does not parse is
//! one item of the list, and every other reader is judged. Nothing is published.
use super::conflict_list::{entities, id, items, readers, strings, what};
use super::emitted_images::{clang, gccs};
use super::equal_undecided::{Case, moved};
use super::one_pass::ONE_PASS;
use super::plan_gaps::{FINE, REFUSED, Ran, TAKEN, count, file, run, run_after};
use super::wp438_judge::run_text;
use super::wp463_ladders::rows;
use super::*;

const STANDARD: &str = "c++20";
const BROKEN: &str = "namespace legacy { struct Old {}; int gone() { return nowhere; } }\n\
    int main() { return legacy::gone(); }\n";
const SAID: &str = "m.cpp:1:55: use of undeclared identifier 'nowhere'";
const BY_HAND: &str = "no step lifts a plan gap: fix the source by hand, or take the unit out of the \
    compilation database, then run again; if the code's own compiler accepts the unit, report \
    the item's words";
const UNCHECKED: &str = "the lines of the steps file could not be checked for this reader";

fn wp1028(name: &str, steps: &str, files: &[(&str, &str)]) -> Ran {
    run(&format!("wp1028-{name}"), STANDARD, steps, files, &[])
}

/// The list of a run with `n` units that did not parse and no other gap.
fn unparsed(ran: &Ran, n: u64) -> Value {
    let list = ran.writes_nothing(n);
    assert_eq!(get_u64(&ran.summary, "units_not_parsed"), Some(n));
    for gap in items(&list).iter().filter(|i| get_str(i, "class") == Some("plan")) {
        assert_eq!(what(gap), ["plan", "unit_not_parsed", "gap", "refused"]);
        assert_eq!(get_u64(readers(gap), "count"), Some(1));
        let place = get_field(gap, "place").unwrap();
        assert!(matches!(get_field(place, "line"), None | Some(Value::Null)), "{gap:?}");
        assert!(rows(gap, "resolutions").is_empty(), "{gap:?}");
        assert_eq!(get_str(gap, "report").unwrap().lines().last(), Some(BY_HAND));
    }
    list
}

/// The item of `m.cpp`, which has no other, and the items of the other readers.
fn apart(list: &Value) -> (&Value, Vec<&Value>) {
    let (gaps, others): (Vec<_>, Vec<_>) =
        items(list).iter().partition(|i| get_str(i, "class") == Some("plan"));
    let [gap] = gaps[..] else { panic!("{list:?}") };
    let [main] = strings(readers(gap), "first")[..] else { panic!("{gap:?}") };
    assert_eq!((file(gap), main.rsplit('/').next()), ("m.cpp", Some("m.cpp")));
    for other in &others {
        assert!(!strings(readers(other), "first").contains(&main), "{other:?}");
    }
    (gap, others)
}

/// §1, §2: one item for the unit, and what the two others give without it.
#[test]
fn wp1028_a_unit_that_does_not_parse_is_one_item_and_the_others_are_judged() {
    let files = [("m.cpp", BROKEN), ("b.cpp", FINE), ("c.cpp", TAKEN)];
    let ran = wp1028("others", "", &files);
    let list = unparsed(&ran, 1);
    assert_eq!((count(&list, "total"), count(&list, "accepted")), (3, 1), "{list:?}");
    let (gap, others) = apart(&list);
    let said = format!("this unit did not parse: {SAID}");
    assert_eq!(get_str(gap, "message"), Some(&*said));
    assert!(get_field(gap, "steps_file").is_none(), "{gap:?}");
    let [taken] = others[..] else { panic!("{list:?}") };
    assert_eq!(what(taken)[..2], ["collision/declaration", "sema_redefinition"]);
    assert_eq!((file(taken), entities(taken)[0]), ("c.cpp", ["legacy::T", "subject", "moves"]));
    let text = fs::read_to_string(ran.root.join("rounds/conflicts.txt")).unwrap();
    let item = text.split("\n\n").find(|item| item.starts_with(id(gap))).unwrap();
    assert!(item.contains(&said) && item.contains(BY_HAND), "{text}");
}

/// §1: a command line that the front end refuses is an item of the same kind.
#[test]
fn wp1028_a_command_that_the_front_end_refuses_is_the_same_item() {
    let files = [("m.cpp", "int main() { return 0; }\n"), ("b.cpp", FINE)];
    let ran = run_after("wp1028-command", STANDARD, "", &files, &[], |db| {
        let commands = fs::read_to_string(db).unwrap();
        let one = commands.lines().find(|line| line.contains("m.cpp")).unwrap();
        let bad = one.replace("\"-c\"", "\"-fvisibility=bogus\", \"-c\"");
        fs::write(db, commands.replace(one, &bad)).unwrap();
    });
    let list = unparsed(&ran, 1);
    assert_eq!((count(&list, "total"), count(&list, "accepted")), (2, 1), "{list:?}");
    let (gap, others) = apart(&list);
    assert!(others.is_empty(), "{list:?}");
    let said = get_str(gap, "message").unwrap();
    assert!(said.starts_with("the front end refused the command: "), "{said}");
    assert!(said.contains("-fvisibility=bogus"), "{said}");
}

/// §3: with the unit repaired the run publishes, and the program has its value.
#[test]
fn wp1028_the_repaired_unit_publishes() {
    let options = [&["--placement-assumptions"], ONE_PASS].concat();
    let edited = BROKEN.replace("nowhere", "7");
    let case = Case::new("wp1028-repaired", &[("m.cpp", &edited), ("b.cpp", FINE)]);
    for compiler in gccs("a unit that parses").iter().chain(&[clang()]) {
        let ran = case.run(compiler, STANDARD, &options);
        moved(&ran, compiler, STANDARD, [7, 7]);
        for field in ["plan_gaps", "units_not_parsed"] {
            assert!(get_field(&ran.summary, field).is_none(), "{}", ran.at);
        }
    }
}

/// §2: a header that the unit shares with a good one is judged by the good one.
#[test]
fn wp1028_an_owned_header_is_judged_by_the_reader_that_parses() {
    let main = format!("#include \"h.h\"\n{BROKEN}");
    for (name, header, accepted) in [
        ("fine", FINE.replace("int ", "inline int "), 1),
        ("taken", TAKEN.replace("T t;", "inline T t;"), 0),
    ] {
        let header = format!("#pragma once\n{header}");
        let files = [("m.cpp", &*main), ("b.cpp", "#include \"h.h\"\n"), ("h.h", &*header)];
        let ran = wp1028(&format!("header-{name}"), "", &files);
        assert_eq!(fs::read_to_string(ran.root.join("src/h.h")).unwrap(), header);
        let list = unparsed(&ran, 1);
        assert_eq!((count(&list, "total"), count(&list, "accepted")), (2, accepted), "{list:?}");
        let (gap, others) = apart(&list);
        let said = get_str(gap, "message").unwrap();
        assert!(said.contains("m.cpp:2:55: use of undeclared"), "{said}");
        // The image has the edited header, for the good reader finds the class twice in it.
        let others: Vec<_> = others.iter().map(|item| (file(item), what(item)[1])).collect();
        let want: &[_] = if accepted == 1 { &[] } else { &[("h.h", "sema_redefinition")] };
        assert_eq!(others, want, "{list:?}");
    }
}

/// §2: with no unit that parses there is nothing to judge, and each is an item.
#[test]
fn wp1028_units_that_all_do_not_parse_are_listed() {
    let files = [("m.cpp", BROKEN), ("b.cpp", "int b = nowhere;\n"), ("c.cpp", "int c = ;\n")];
    for n in [1, 3] {
        let ran = wp1028(&format!("all-{n}"), "", &files[..n]);
        let list = unparsed(&ran, n as u64);
        assert_eq!((count(&list, "total"), count(&list, "accepted")), (n as u64, 0));
        assert_eq!(items(&list).len(), n, "{list:?}");
    }
}

/// §2: a unit that is cut short by a missing include has no record of what it read, so an
/// owned file that it alone reads seems to be read by none.
#[test]
fn wp1028_a_missing_include_does_not_end_the_run() {
    let main = "#include \"part.cc\"\n#include \"absent.h\"\nint main() { return part(); }\n";
    let files = [("m.cpp", main), ("part.cc", "int part() { return 0; }\n"), ("b.cpp", FINE)];
    let ran = wp1028("include", "", &files);
    assert!(ran.said.contains("closure_gap: 1 owned file(s) read by no unit"), "{}", ran.said);
    let list = unparsed(&ran, 1);
    assert_eq!((count(&list, "total"), count(&list, "accepted")), (2, 1), "{list:?}");
    let (gap, others) = apart(&list);
    assert!(others.is_empty(), "{list:?}");
    let said = get_str(gap, "message").unwrap();
    assert!(said.contains("m.cpp:2:10: ") && said.contains("absent.h"), "{said}");
}

/// §2: a line of the steps file can be about what only that unit has.
#[test]
fn wp1028_a_line_about_what_only_that_unit_has_does_not_end_the_run() {
    let waive = format!("waive {} {} \"seen\"\n", "0".repeat(16), "0".repeat(16));
    let files = [("m.cpp", BROKEN), ("b.cpp", FINE)];
    for (name, steps, unchecked) in [
        ("rename", "rename legacy::Older Old class\n", true),
        ("stay", "stay legacy::Old\n", true),
        ("waive", &*waive, true),
        ("bound", "stay legacy::one\n", false),
    ] {
        let ran = wp1028(&format!("line-{name}"), steps, &files);
        let list = unparsed(&ran, 1);
        assert_eq!(count(&list, "accepted"), 1, "{name}: {list:?}");
        let (gap, _) = apart(&list);
        assert_eq!(get_str(gap, "steps_file"), unchecked.then_some(UNCHECKED), "{name}");
        assert!(!ran.said.contains("checked: rename"), "{name}: {}", ran.said);
        assert!(get_field(&ran.summary, "renames_checked").is_none(), "{name}");
    }
}

/// `bad` units of `selected` do not parse, `m.cpp` among them.
fn many(name: &str, bad: usize, selected: usize, steps: &str) -> Ran {
    many_after(name, bad, selected, steps, |_| ())
}

/// `configure` can change the compile database before the run.
fn many_after(
    name: &str,
    bad: usize,
    selected: usize,
    steps: &str,
    configure: impl FnOnce(&Path),
) -> Ran {
    let texts: Vec<_> = (0..selected)
        .map(|n| match n {
            0 => ("m.cpp".to_owned(), BROKEN.to_owned()),
            _ if n < bad => (format!("u{n}.cpp"), format!("int v{n} = nowhere{};\n", n.min(7))),
            _ => (format!("u{n}.cpp"), format!("namespace legacy {{ int v{n}; }}\n")),
        })
        .collect();
    let files: Vec<_> = texts.iter().map(|(file, text)| (&**file, &**text)).collect();
    run_after(&format!("wp1028-{name}"), STANDARD, steps, &files, &[], configure)
}

/// §4: more than half of the units, and at least ten, end the run before anything is judged,
/// also with a line `rename` that was not done. That line is not said to be checked.
#[test]
fn wp1028_too_many_units_that_do_not_parse_end_the_run() {
    let ran = many("above", 11, 20, "rename legacy::v19 other variable\n");
    assert_eq!((ran.code, ran.stop()), (1, "fold_error"), "{}", ran.said);
    assert!(!ran.root.join("rounds/conflicts.json").exists(), "{}", ran.said);
    assert!(!ran.root.join("final.patch").exists(), "{}", ran.said);
    let (_, told) = ran.said.split_once("11 of 20 selected units did not parse").unwrap();
    let told: Vec<_> = told.lines().skip(1).take_while(|line| line.starts_with("  ")).collect();
    assert_eq!(told.len(), 5, "{}", ran.said);
    let first = "  4 unit(s): use of undeclared identifier 'nowhere7' (at ";
    assert!(told[0].starts_with(first), "{told:?}");
    assert!(told[1].starts_with("  1 unit(s): "), "{told:?}");
    assert!(!ran.said.contains("checked: rename"), "{}", ran.said);
    for field in ["plan_gaps", "units_not_parsed", "renames_checked"] {
        assert!(get_field(&ran.summary, field).is_none(), "{}", ran.said);
    }
}

/// §4: half of them, or fewer than ten, are a list.
#[test]
fn wp1028_as_many_units_as_the_cap_are_listed() {
    for (name, bad, selected) in [("half", 10, 20), ("nine", 9, 9)] {
        let ran = many(name, bad, selected, "");
        let list = unparsed(&ran, bad as u64);
        let counts = (count(&list, "total"), count(&list, "accepted"));
        assert_eq!(counts, (selected as u64, (selected - bad) as u64), "{list:?}");
        assert_eq!(items(&list).len(), bad, "{list:?}");
        assert!(!ran.said.contains("selected units did not parse"), "{}", ran.said);
    }
}

/// §5: a run that lists nothing ends as before, and says no more than before.
#[test]
fn wp1028_a_run_without_a_list_ends_as_before() {
    let root = test_root("wp1028-not-judged");
    let given = ["--placement-assumptions", "--unlisted-readonly"];
    for (tag, more) in [
        ("ladders", &["--site-ladders"][..]),
        ("back-out", &["--judged-control", "--back-out"]),
        ("passes", &["--judged-control", "--passes", "2"]),
    ] {
        let root = root.join(tag);
        fs::create_dir_all(&root).unwrap();
        let options = [&given[..], more].concat();
        let files = [("b.cpp", FINE)];
        let (code, said) = run_text(&root, "40", BROKEN, "", &files, (&options, STANDARD), |_| ());
        assert_eq!(code, 1, "{tag}: {said}");
        assert!(said.contains("(fold_error), plan refused"), "{tag}: {said}");
        let first = said.lines().find(|line| line.contains(" has errors: ")).unwrap();
        assert!(first.ends_with(SAID), "{tag}: {said}");
        for not in ["plan gaps", "this unit did not parse", "selected units did not"] {
            assert!(!said.contains(not), "{tag}: {said}");
        }
    }
}

/// A namespace that a macro opens in an arm of a condition: only the placement assumptions
/// let the header move.
const PLACED: &str = "#pragma once\n#ifdef A6_SCOPE\n#define WRAP namespace hidden {\nWRAP\n\
    #undef WRAP\n#define WRAP }\nWRAP\n#endif\nnamespace legacy {\n\
    inline int move() { return 1; }\nnamespace {\nint stay() { return 2; }\n\
    int other() { return 3; }\n}\n}\n";

/// The line of the steps file for [`PLACED`].
const STAY: &str = "stay legacy::(anonymous namespace)::stay()\n";

/// A source that uses the header [`PLACED`].
fn user(name: &str) -> String {
    format!(
        "#include \"h.h\"\nint {name}() {{ return legacy::move() + legacy::stay() + \
         legacy::other(); }}\n"
    )
}

/// The items of all readers but the one with a plan gap, the count of accepted readers, what
/// the run says of the placement assumptions, and the count of readers that the digest decides.
/// A reader whose text and headers do not change is not one of those.
fn others(ran: &Ran) -> (Vec<String>, u64, String, u64) {
    let list = ran.list();
    let root = ran.root.canonicalize().unwrap();
    let others = items(&list).iter().filter(|i| get_str(i, "class") != Some("plan"));
    let others = others.map(|item| {
        let said = json::write_pretty(item).unwrap().replace(root.to_str().unwrap(), "ROOT");
        // With rows of the outcome digest the evidence is an object that has its id.
        let evidence = get_field(item, "evidence").unwrap();
        let evidence = evidence.as_str().or_else(|| get_str(evidence, "id")).unwrap();
        said.replace(id(item), "ID").replace(evidence, "EVIDENCE")
    });
    let line = ran.said.lines().find(|line| line.starts_with("migrate run: ")).unwrap();
    let assumed = line.split("assumptions=").nth(1).unwrap().to_owned();
    let judged = get_u64(&list, "decided_by_digest").unwrap();
    (others.collect(), count(&list, "accepted"), assumed, judged)
}

/// Adds the empty file `x.S` to the database, with the command of `m.cpp` but for its
/// standard. Slip does not take such an entry as a unit.
fn with_assembly(db: &Path) {
    fs::write(db.with_file_name("x.S"), "").unwrap();
    let commands = fs::read_to_string(db).unwrap();
    let one = commands.lines().find(|line| line.contains("m.cpp")).unwrap();
    let other = one.replace("m.cpp", "x.S").replace(&format!("\"-std={STANDARD}\", "), "");
    let other = format!("{},\n", other.trim_end_matches(','));
    fs::write(db, commands.replacen("[\n", &format!("[\n{other}"), 1)).unwrap();
}

/// §2: the other readers are judged as they are without the unit, also where the plan needs
/// the placement assumptions.
#[test]
fn wp1028_the_placement_assumptions_are_as_without_the_unit() {
    let (first, second) = (user("first"), user("second"));
    let good = [("a.cpp", &*first), ("b.cpp", &*second), ("c.cpp", TAKEN), ("h.h", PLACED)];
    let header = format!("#include \"h.h\"\n{BROKEN}");
    let plain = [("b.cpp", FINE), ("c.cpp", TAKEN)];
    let seen = |name: &str, main: &str, steps: &str, good: &[(&str, &str)]| {
        others(&wp1028(name, steps, &[&[("m.cpp", main)][..], good].concat()))
    };
    let fine = "int main() { return 0; }\n";
    for (tag, steps, good, bad) in [
        ("plain", "", &plain[..], &[("alone", BROKEN)][..]),
        ("placed", STAY, &good, &[("alone", BROKEN), ("header", &header)]),
    ] {
        let without = seen(&format!("{tag}-without"), fine, steps, good);
        for (name, main) in bad {
            let with = seen(&format!("{tag}-{name}"), main, steps, good);
            let at = format!("{tag} {name}: {} {}", with.2, without.2);
            assert_eq!(with.0.join("\n"), without.0.join("\n"), "{at}");
            // The unit itself is the one reader more that accepts nothing.
            assert_eq!(with.1 + 1, without.1, "{at}");
            // The two users of the header are judged only if it moves.
            assert_eq!(with.3, without.3, "{at}");
            assert!(tag != "placed" || with.3 == 2, "{at}: {}", with.3);
        }
    }
}

/// §2: the same with an entry that is no unit, as an assembly file. It is asked which macros
/// of the owned files it reads, and the listed unit has no record of those. A unit that the
/// extract refused has none either.
#[test]
fn wp1028_an_excluded_entry_keeps_the_placement_assumptions_too() {
    let (first, second) = (user("first"), user("second"));
    let good = [("a.cpp", &*first), ("b.cpp", &*second), ("c.cpp", TAKEN), ("h.h", PLACED)];
    let seen = |name: &str, main: &str| {
        let files = [&[("m.cpp", main)][..], &good].concat();
        let name = format!("wp1028-assembly-{name}");
        let ran = run_after(&name, STANDARD, STAY, &files, &[], with_assembly);
        let assumed = get_field(&ran.summary, "assumptions").unwrap();
        assert_eq!(rows(assumed, "excluded").len(), 1, "{}", ran.said);
        others(&ran)
    };
    let without = seen("without", "int main() { return 0; }\n");
    // The file is `x.S`, which is below an owned directory.
    let on = "on(withheld 1 files, 0 macros)";
    assert!(without.2.starts_with(on), "{}", without.2);
    // Its two users are judged only if the header moves, for which the assumptions are needed.
    assert_eq!(without.3, 2, "{:?}", without.0);
    for (name, main) in [("unparsed", BROKEN), ("refused", REFUSED)] {
        let with = seen(name, main);
        assert!(with.2.starts_with(on), "{name}: {}", with.2);
        assert_eq!(with.0.join("\n"), without.0.join("\n"), "{name}");
        assert_eq!(with.1 + 1, without.1, "{name}");
        assert_eq!(with.3, 2, "{name}");
    }
}

/// §2, §5: a run that lists nothing has no assumptions with such a unit, and says the same of
/// the excluded entry as before.
#[test]
fn wp1028_an_excluded_entry_of_a_run_without_a_list_is_as_before() {
    let root = test_root("wp1028-assembly-not-judged");
    let options = ["--placement-assumptions", "--site-ladders", "--unlisted-readonly"];
    let files = [("b.cpp", FINE)];
    let (code, said) =
        run_text(&root, "40", BROKEN, "", &files, (&options, STANDARD), with_assembly);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("(fold_error), plan refused"), "{said}");
    assert!(said.contains("assumptions=off(1 excluded, 0 unselected, 1 failed)"), "{said}");
}

/// §2: over the limit the assumptions are off, with an excluded entry and without one.
#[test]
fn wp1028_over_the_limit_the_placement_assumptions_are_off() {
    let plain = many("off", 11, 20, "");
    let beside = many_after("off-assembly", 11, 20, "", with_assembly);
    for (ran, excluded) in [(plain, 0), (beside, 1)] {
        assert_eq!((ran.code, ran.stop()), (1, "fold_error"), "{}", ran.said);
        let off = format!(
            "placement assumptions requested but disabled \
             (assumptions=off({excluded} excluded, 0 unselected, 11 failed))"
        );
        assert!(ran.said.contains(&off), "{}", ran.said);
    }
}

/// §4: a unit that the extract refused does not count toward the limit. With it these are 11
/// of 11.
#[test]
fn wp1028_a_refused_unit_does_not_count_toward_the_limit() {
    let texts: Vec<_> = (1..=10)
        .map(|n| match n {
            1..=5 => (format!("u{n}.cpp"), format!("int v{n} = nowhere;\n")),
            _ => (format!("r{n}.cpp"), REFUSED.replace("int g()", &format!("int g{n}()"))),
        })
        .collect();
    let mut files = vec![("m.cpp", BROKEN)];
    files.extend(texts.iter().map(|(file, text)| (&**file, &**text)));
    let ran = wp1028("refused", "", &files);
    let list = ran.writes_nothing(11);
    assert_eq!(get_u64(&ran.summary, "units_not_parsed"), Some(6), "{}", ran.said);
    assert_eq!((count(&list, "total"), count(&list, "accepted")), (11, 0), "{list:?}");
}

/// §2: the survey that is made again with the placements asks a listed unit for no evidence.
#[test]
fn wp1028_the_placements_of_the_survey_are_checked_without_the_unit() {
    let header = PLACED.replace(
        "namespace {\n",
        "#if 1\ninline int together() { return 4; }\ninline int guarded() { return 5; }\n\
         #endif\ninline int later_hold() { return 6; }\nnamespace {\n",
    );
    let (first, second) = (user("first"), user("second"));
    let files = [("m.cpp", BROKEN), ("a.cpp", &first), ("b.cpp", &second), ("h.h", &header)];
    let steps = format!("{STAY}stay legacy::guarded()\nstay legacy::later_hold()\n");
    let ran = wp1028("survey", &steps, &files);
    assert!(!ran.said.contains("placement evidence changed"), "{}", ran.said);
    unparsed(&ran, 1);
    // The survey was made again, for this is written after its check. With the listed unit among
    // those that are asked for the placements, none is found and the survey is not made again.
    assert!(ran.root.join("store/placement-hazards.0").is_file(), "{}", ran.said);
}
