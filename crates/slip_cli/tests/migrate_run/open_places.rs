//! WP-1133 (`spec/landed/migrate/WP-1133.md`): the open places of an image that is refused as
//! a whole are items, one for each file and answer, whatever else the list has.
use super::conflict_list::{items, readers, strings, what};
use super::equal_digest_rows::{CLASH, PART, PART_DEP};
use super::plan_gaps::ENGINE;
use super::wp438_judge::run_text;
use super::wp463_ladders::{report, rows};
use super::*;

const STANDARDS: [&str; 2] = ["c++20", "c++23"];
const SLOT: [&str; 4] = ["proof", "slot", "gap", "refused"];
const MERGE: [&str; 2] = ["collision/declaration", "ownership_merge"];
const WHOLE: &str = "each reader accepts what it reads, and the image as a whole is refused";

/// `both` reads each section three times: in the two classes, and in a class of its own that has
/// a member `Info`. That reading makes no claim, so the unit has no offer for the name, and no
/// record of it answers for the place (WP-1132). Without the third class it has an answer.
fn both(sections: &[(&str, String)]) -> String {
    let all = sections.iter().map(|(file, _)| format!("#include \"{file}\"\n"));
    format!(
        "#include \"link.h\"\n#include \"eval.h\"\n\
         struct Own {{\nstruct Info {{ int at; }};\n\
         #define GET_LINK_PROTO\n{}#undef GET_LINK_PROTO\n}};\n\
         bool both(legacy::interp::Link &l, legacy::interp::Eval &e) \
         {{ return l.emitAdd0({{1}}) || e.emitAdd0({{2}}); }}\n",
        all.collect::<String>()
    )
}
const INFO: &str = "#pragma once\n\
    namespace legacy { namespace interp { struct Info { int at; }; } }\n";

/// A file with `n` functions `emit<name><i>`, each declared on one line for both classes.
fn section(name: &str, n: usize) -> String {
    let all = |one: &dyn Fn(usize) -> String| (0..n).map(one).collect::<String>();
    let of = |class: &str, value: bool| {
        all(&|i| format!("bool {class}::emit{name}{i}(const Info &) {{ return {value}; }}\n"))
    };
    format!(
        "#if defined(GET_EVAL_PROTO) || defined(GET_LINK_PROTO)\n{}#endif\n\
         #ifdef GET_LINK_IMPL\n{}#endif\n#ifdef GET_EVAL_IMPL\n{}#endif\n",
        all(&|i| format!("bool emit{name}{i}(const Info &);\n")),
        of("Link", true),
        of("Eval", false),
    )
}

/// The program whose unit `both` leaves the name of each line of `sections` without an answer.
fn open(sections: &[(&str, String)]) -> Vec<(String, String)> {
    program(&both(sections), sections)
}

/// The program, where each class includes each of `sections`, and `main` is a unit.
fn program(main: &str, sections: &[(&str, String)]) -> Vec<(String, String)> {
    let includes = |macros: &str| {
        let all = sections.iter().map(|(file, _)| format!("#include \"{file}\"\n"));
        format!("#define {macros}\n{}#undef {macros}\n", all.collect::<String>())
    };
    let class = |class: &str, guard: &str| {
        let proto = includes(&format!("GET_{guard}_PROTO"));
        format!(
            "#pragma once\n#include \"info.h\"\nnamespace legacy {{ namespace interp {{\n\
             class {class} {{\npublic:\n{proto}}};\n}} }}\n"
        )
    };
    let unit = |header: &str, guard: &str| {
        let bodies = includes(&format!("GET_{guard}_IMPL"));
        format!(
            "#include \"{header}\"\nusing namespace legacy;\n\
             using namespace legacy::interp;\n{bodies}"
        )
    };
    let files = [
        ("m.cpp", main.to_owned()),
        ("info.h", INFO.to_owned()),
        ("link.h", class("Link", "LINK")),
        ("eval.h", class("Eval", "EVAL")),
        ("link.cpp", unit("link.h", "LINK")),
        ("eval.cpp", unit("eval.h", "EVAL")),
    ];
    let files = files.into_iter().chain(sections.iter().cloned());
    files.map(|(file, text)| (file.to_owned(), text)).collect()
}

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
}

fn run(
    name: &str,
    (judgments, standard): (&str, &str),
    files: &[(String, String)],
    more: &[(&str, &str)],
) -> Ran {
    let root = test_root(&format!("wp1133-{name}-{judgments}-{}", &standard[3..]));
    let [rounds, declared] = ["rounds", "declared"].map(|f| root.join(f).display().to_string());
    let own = ["--rounds-dir", &rounds, "--declared", &declared];
    let options = [ENGINE, &own].concat();
    let all = files.iter().map(|(file, text)| (&**file, &**text)).chain(more.iter().copied());
    let all: Vec<_> = all.collect();
    let [(_, main), rest @ ..] = &all[..] else { panic!("no file") };
    let (code, said) = run_text(&root, judgments, main, "", rest, (&options, standard), |_| ());
    Ran { root, code, said }
}

/// An item of open places, as a reader of the list sees it.
#[derive(Debug, Eq, PartialEq)]
struct Open {
    file: String,
    answer: String,
    places: u64,
    lines: Vec<u64>,
    names: Vec<(String, u64)>,
    readers: u64,
    first: Vec<String>,
}

fn base(path: &str) -> String {
    path.rsplit('/').next().unwrap().to_owned()
}

fn open_of(item: &Value, file: &str) -> Open {
    let number = |of: &Value, key: &str| get_u64(of, key).unwrap();
    let named = |of: &Value| get_str(of, "name").unwrap().to_owned();
    let readers = readers(item);
    Open {
        file: base(file),
        answer: get_str(item, "answer").unwrap().to_owned(),
        places: number(item, "places"),
        lines: rows(item, "first").iter().map(|at| number(at, "line")).collect(),
        names: rows(item, "names").iter().map(|of| (named(of), number(of, "places"))).collect(),
        readers: number(readers, "count"),
        first: strings(readers, "first").into_iter().map(base).collect(),
    }
}

fn info(file: &str, places: u64, lines: &[u64]) -> Open {
    Open {
        file: file.to_owned(),
        answer: "Unobserved".to_owned(),
        places,
        lines: lines.to_vec(),
        names: vec![("Info".to_owned(), places)],
        readers: 3,
        first: ["eval.cpp", "link.cpp", "m.cpp"].map(str::to_owned).to_vec(),
    }
}

impl Ran {
    fn control(&self) -> Value {
        let summary = json::parse(&fs::read(self.root.join("summary.json")).unwrap()).unwrap();
        report(&summary).get("judged_control").unwrap().clone()
    }

    /// Nothing is published: the class and the kind of the items that are of no open place,
    /// with the text of the list. The others come last, are `wanted`, and no step is
    /// offered for them. The list, its text and the summary count them.
    fn refused(&self, wanted: &[Open]) -> (Vec<[String; 2]>, String) {
        assert_eq!(self.code, 1, "{}", self.said);
        for file in ["final.patch", "vfs.json", "declared"] {
            assert!(!self.root.join(file).exists(), "{file}: {}", self.said);
        }
        let [list, text] = ["conflicts.json", "conflicts.txt"]
            .map(|file| fs::read_to_string(self.root.join("rounds").join(file)).unwrap());
        let list = json::parse(list.as_bytes()).unwrap();
        let (open, others): (Vec<_>, Vec<_>) =
            items(&list).iter().partition(|item| what(item) == SLOT);
        let roots = others.iter().filter(|item| item.get("after").is_none()).count();
        for item in &items(&list)[..roots] {
            assert_ne!(what(item), SLOT, "{text}");
        }
        for item in &open {
            assert!(rows(item, "resolutions").is_empty(), "{text}");
            assert!(get_str(item, "step").unwrap().starts_with("none"), "{text}");
            let helps = get_str(item, "helps").unwrap();
            assert!(helps.contains("by hand") && helps.contains("smallest program"), "{text}");
            let message = get_str(item, "message").unwrap();
            let never = "no reader's record answers for these places; more judgments do not \
                         change that";
            assert_eq!(message == never, get_str(item, "answer") == Some("Unobserved"), "{text}");
        }
        let file = |item: &Value| get_str(item.get("place").unwrap(), "file").unwrap().to_owned();
        let of_list: Vec<_> = open.iter().map(|item| open_of(item, &file(item))).collect();
        assert_eq!(of_list, wanted, "{text}");

        let places: u64 = wanted.iter().map(|open| open.places).sum();
        let control = self.control();
        let summary = get_field(&control, "conflicts").unwrap();
        for of in [&list, summary] {
            let of = get_field(of, "open_places").unwrap();
            let told = ["places", "files"].map(|key| get_u64(of, key));
            assert_eq!(told, [Some(places), Some(wanted.len() as u64)], "{text}");
        }
        let in_summary = items(get_field(summary, "open_places").unwrap());
        let in_summary = in_summary.iter().map(|of| open_of(of, get_str(of, "file").unwrap()));
        assert_eq!(in_summary.collect::<Vec<_>>(), wanted);
        let count = format!(": {places} open place(s) in {} file(s)", wanted.len());
        assert!(text.lines().next().unwrap().ends_with(&count), "{text}");
        for open in &open {
            let lines = text.split("\n\n").find(|of| of.starts_with(get_str(open, "id").unwrap()));
            assert!(lines.unwrap().lines().count() <= 12, "{text}");
        }
        let kind = |item: &&Value| [what(item)[0], what(item)[1]].map(str::to_owned);
        (others.iter().map(kind).collect(), text)
    }
}

/// §1, whatever else the list has. After one judgment two readers do not parse. The third one
/// reads `Info` of the first section with them, and the other two places only they read.
#[test]
fn wp1133_an_open_place_is_an_item_after_each_number_of_judgments() {
    let files = open(&[("ops.inc", section("Add", 1))]);
    for standard in STANDARDS {
        for judgments in ["1", "3", "5"] {
            let ran = run("one", (judgments, standard), &files, &[]);
            let parsed = judgments != "1";
            let answer = if parsed { "Unobserved" } else { "Blinded" }.to_owned();
            let (others, text) = ran.refused(&[Open { answer, ..info("ops.inc", 1, &[2]) }]);
            assert_eq!((others.is_empty(), text.starts_with(WHOLE)), (parsed, parsed), "{text}");
        }
    }
}

/// §2: one item for the places of a file, of which the first five are shown.
#[test]
fn wp1133_forty_open_places_of_a_file_are_one_item() {
    let files = open(&[("ops.inc", section("Add", 40))]);
    for standard in STANDARDS {
        let ran = run("forty", ("3", standard), &files, &[]);
        let (others, text) = ran.refused(&[info("ops.inc", 40, &[2, 3, 4, 5, 6])]);
        assert_eq!(others, Vec::<[String; 2]>::new(), "{text}");
        assert!(
            text.contains("Unobserved: 40 place(s), first line 2 `Info`, line 3 `Info`, "),
            "{text}"
        );
        assert!(text.contains("names: `Info` 40\n"), "{text}");
        assert!(text.contains("read by 3 reader(s): "), "{text}");
    }
}

/// §2: `first` and the text have three of the readers of the places, and `all_readers` has each
/// of them by name, in every list and in the summary.
#[test]
fn wp1149_an_item_of_open_places_names_every_reader() {
    let files = program(BOTH, &[("ops.inc", section("Add", 1))]);
    let more = ["y.cpp", "a.cpp", "x.cpp"].map(|file| (file, "#include \"link.h\"\n"));
    let all = ["a.cpp", "eval.cpp", "link.cpp", "m.cpp", "x.cpp", "y.cpp"];
    for standard in STANDARDS {
        let ran = run("names", ("3", standard), &files, &more);
        let first = all[..3].iter().map(|file| (*file).to_owned()).collect();
        let wanted = Open { readers: 6, first, ..info("ops.inc", 1, &[2]) };
        let (_, text) = ran.refused(&[wanted]);
        let line = text.lines().find(|line| line.contains("read by 6 reader(s): ")).unwrap();
        assert_eq!(line.matches(".cpp").count(), 3, "{text}");

        let named = |item: &Value| -> Vec<_> {
            strings(readers(item), "all_readers").into_iter().map(base).collect()
        };
        let list = |file: &str| {
            json::parse(&fs::read(ran.root.join("rounds").join(file)).unwrap()).unwrap()
        };
        for list in ["conflicts.json", "conflicts.judgment-1.json"].map(list) {
            let open: Vec<_> = items(&list).iter().filter(|item| what(item) == SLOT).collect();
            assert!(!open.is_empty(), "{text}");
            for item in open {
                assert_eq!(named(item), all, "{text}");
            }
        }
        let control = ran.control();
        let summary = get_field(get_field(&control, "conflicts").unwrap(), "open_places").unwrap();
        assert_eq!(items(summary).iter().map(named).collect::<Vec<_>>(), [all], "{text}");
    }
}

/// §2: the places of two files are two items.
#[test]
fn wp1133_two_files_with_open_places_are_two_items() {
    let sections = [("ops.inc", section("Add", 1)), ("subs.inc", section("Sub", 2))];
    let files = open(&sections);
    for standard in STANDARDS {
        let ran = run("files", ("3", standard), &files, &[]);
        let wanted = [info("ops.inc", 1, &[2]), info("subs.inc", 2, &[2, 3])];
        let (others, text) = ran.refused(&wanted);
        assert_eq!(others, Vec::<[String; 2]>::new(), "{text}");
    }
}

/// §1: beside two declarations that become one, which come first. The units have no directive
/// of the old root, for the plan that looks past the clash has an error there.
#[test]
fn wp1133_an_open_place_is_listed_beside_a_clash() {
    let mut files = open(&[("ops.inc", section("Add", 1))]);
    for (_, text) in &mut files {
        *text = text.replace("using namespace legacy;\n", "");
    }
    for standard in STANDARDS {
        let ran = run("clash", ("3", standard), &files, &CLASH);
        let (others, text) = ran.refused(&[info("ops.inc", 1, &[2])]);
        assert_eq!(others, [MERGE], "{text}");
    }
}

/// §3: the plan that looks past the clash has errors at the directives of the old root, which
/// blind more places. Its items are of another image: the count, the summary and the first
/// line are of the image that was proposed, which each reader accepts.
#[test]
fn wp1133_what_only_a_plan_past_a_clash_shows_is_not_counted() {
    let files = open(&[("ops.inc", section("Add", 1))]);
    for standard in STANDARDS {
        let ran = run("past", ("3", standard), &files, &CLASH);
        assert_eq!(ran.code, 1, "{}", ran.said);
        let [list, text] = ["conflicts.json", "conflicts.txt"]
            .map(|file| fs::read_to_string(ran.root.join("rounds").join(file)).unwrap());
        let list = json::parse(list.as_bytes()).unwrap();
        let (past, proposed): (Vec<_>, Vec<_>) =
            items(&list).iter().partition(|item| item.get("seen_past").is_some());
        // What the two conditions of §3 leave out is there.
        let (slots, errors): (Vec<_>, Vec<_>) =
            past.into_iter().partition(|item| what(item)[1] == "slot");
        assert!(slots.iter().any(|item| get_str(item, "answer") == Some("Blinded")), "{text}");
        let refused = |item: &&Value| get_u64(readers(item), "count") > Some(0);
        assert!(errors.iter().any(refused), "{text}");

        let kinds: Vec<_> = proposed.iter().map(|item| what(item)[1]).collect();
        assert_eq!(kinds, ["ownership_merge", "slot"], "{text}");
        let control = ran.control();
        let summary = get_field(&control, "conflicts").unwrap();
        for of in [&list, summary] {
            let of = get_field(of, "open_places").unwrap();
            assert_eq!(["places", "files"].map(|key| get_u64(of, key)), [Some(1); 2], "{text}");
        }
        let in_summary = items(get_field(summary, "open_places").unwrap());
        let in_summary = in_summary.iter().map(|of| open_of(of, get_str(of, "file").unwrap()));
        assert_eq!(in_summary.collect::<Vec<_>>(), [info("ops.inc", 1, &[2])]);
        let first = format!("{WHOLE}: 1 open place(s) in 1 file(s)");
        assert_eq!(text.lines().next(), Some(&*first), "{text}");
    }
}

/// §1: a reader that needs its outcome digest is refused again when the image is. What the
/// records have against it explains nothing, and the place is the one item.
#[test]
fn wp1133_an_open_place_takes_the_place_of_the_rows_of_an_equal_digest() {
    let files = open(&[("ops.inc", section("Add", 1))]);
    let digest = [("part.cpp", PART), ("dep/part.h", PART_DEP)];
    for standard in STANDARDS {
        let ran = run("digest", ("3", standard), &files, &digest);
        let (others, text) = ran.refused(&[info("ops.inc", 1, &[2])]);
        assert_eq!(others, Vec::<[String; 2]>::new(), "{text}");
        assert!(text.starts_with(WHOLE), "{text}");
        assert!(text.contains("not listed: 2 row(s) of 1 reader(s) whose"), "{text}");
    }
}

/// §4: where no unit reads the section twice the run publishes, and nothing is said of places.
#[test]
fn wp1133_a_published_run_has_no_field_of_open_places() {
    let main =
        "#include \"link.h\"\nbool one(legacy::interp::Link &l) { return l.emitAdd0({1}); }\n";
    let files = program(main, &[("ops.inc", section("Add", 1))]);
    for standard in STANDARDS {
        let ran = run("published", ("3", standard), &files, &[]);
        assert_eq!(ran.code, 0, "{}", ran.said);
        assert!(!fs::read_to_string(ran.root.join("final.patch")).unwrap().is_empty());
        assert!(!ran.root.join("rounds/conflicts.json").exists());
        let summary = fs::read_to_string(ran.root.join("summary.json")).unwrap();
        assert!(!summary.contains("open_places"), "{summary}");
    }
}
