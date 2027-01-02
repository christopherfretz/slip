//! WP-1129 (`spec/landed/migrate/WP-1129.md`, `spec/landed/migrate/WP-950.md` §1). A class
//! that moves and a class of the destination become one. No unit reads both, so each parses
//! alone, and only the lists of what each unit declares tell it. A unit of the database does,
//! whether it has an owned file or not. What no unit declares is not seen.
use super::conflict_list::{entities, items, strings, what};
use super::conflict_resolutions::{file, shell, steps};
use super::wp584_operators::write_image;
use super::wp636_stays::gccs;
use super::*;
use std::process::Command;

/// All that a unit of the move reads of the library.
const DEP: &str = "#pragma once\nnamespace neu { class Graph; }\n";
const RES: &str = "#pragma once
namespace legacy { struct Node { int print() const; }; struct Graph_legacy { Node n; }; }
";
/// The same line of `res.h` after the move.
const MOVED: &str =
    "namespace neu { struct Node { int print() const; }; struct Graph_legacy { Node n; }; }";
const MAIN: &str = "#include \"dep.h\"
#include \"res.h\"
int legacy::Node::print() const { return 0; }
int main() { legacy::Graph_legacy g; return g.n.print(); }
";
const LIBRARY: &str =
    "namespace neu { struct Node { int print() const; }; class Graph { Node n; }; }
int neu::Node::print() const { return 1; }
";
/// The library's header: the class with its member, which is not defined.
const LIBRARY_H: &str = "#pragma once
namespace neu { struct Node { int print() const; }; class Graph { Node n; }; }
";
/// The program with a function in the place of the classes.
const PRINT: [(&str, &str); 2] = [
    ("res.h", "#pragma once\nnamespace legacy { int print(int); }\n"),
    (
        "m.cpp",
        "#include \"res.h\"
int legacy::print(int) { return 0; }
int main() { return legacy::print(1); }
",
    ),
];
const RENAME: &str = "rename legacy::Node Node_legacy class";

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
    summary: Value,
}

/// Only `res.h` and `m.cpp` are owned. The database has `m.cpp` and `units`.
fn run(tag: &str, units: &[(&str, &str)], more: &[(&str, &str)], steps: &str) -> Ran {
    run_with(tag, units, more, steps, &[])
}

fn run_with(
    tag: &str,
    units: &[(&str, &str)],
    more: &[(&str, &str)],
    steps: &str,
    options: &[&str],
) -> Ran {
    run_flagged(tag, units, more, steps, options, "")
}

/// The command of each of `units`, and not that of `m.cpp`, has `flag` too.
fn run_flagged(
    tag: &str,
    units: &[(&str, &str)],
    more: &[(&str, &str)],
    steps: &str,
    options: &[&str],
    flag: &str,
) -> Ran {
    let root = test_root(&format!("wp1129-{tag}"));
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let own = [("dep.h", DEP), ("res.h", RES), ("m.cpp", MAIN)];
    // A later one of a name takes the place of the program's.
    for (name, text) in own.iter().chain(units).chain(more) {
        fs::write(src.join(name), text).unwrap();
    }
    let commands: Vec<_> = ["m.cpp"].into_iter().chain(units.iter().map(|unit| unit.0)).collect();
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &commands);
    if !flag.is_empty() {
        let mut text = fs::read_to_string(&db).unwrap();
        for (name, _) in units {
            let end = format!("\"-c\", \"{}/{name}\"", src.display());
            assert_eq!(text.matches(&end).count(), 1, "{text}");
            text = text.replace(&end, &format!("\"{flag}\", {end}"));
        }
        fs::write(&db, text).unwrap();
    }
    let policy = root.join("steps");
    fs::write(&policy, steps).unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "neu", "-j", "1"]);
    args.extend(os(&["--placement-assumptions", "--unlisted-readonly"]));
    for (flag, path) in [
        ("--db", db),
        ("--policy", policy),
        ("--owned", src.join("res.h")),
        ("--owned", src.join("m.cpp")),
        ("--relative-to", src.clone()),
        ("--store", root.join("store")),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
        ("--declared", root.join("declared")),
        ("--rounds-dir", root.join("rounds")),
        ("--summary", root.join("summary.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    args.extend(one_pass(options));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    let said = format!("{out}\n{err}");
    let summary = fs::read(root.join("summary.json")).unwrap_or_else(|_| panic!("{said}"));
    Ran { root, code, said, summary: json::parse(&summary).unwrap() }
}

impl Ran {
    /// Nothing is published. The list of the causes.
    fn list(&self) -> Value {
        let stop = get_str(&self.summary, "stop_reason");
        assert_eq!((self.code, stop), (1, Some("conflicts")), "{}", self.said);
        for file in ["final.patch", "vfs.json"] {
            assert!(!self.root.join(file).exists(), "{file}: {}", self.said);
        }
        json::parse(&fs::read(self.root.join("rounds/conflicts.json")).unwrap()).unwrap()
    }

    /// The image is published, and has `line` in `res.h`.
    fn published(&self, line: &str) {
        let stop = get_str(&self.summary, "stop_reason");
        assert_eq!((self.code, stop), (0, Some("refusal_free")), "{}", self.said);
        let patch = fs::read_to_string(self.root.join("final.patch")).unwrap();
        assert!(patch.lines().any(|l| l.strip_prefix('+') == Some(line)), "{patch}");
    }

    /// The linker's errors, or what the program returns, before the edits and after them: by
    /// Clang and by each GCC that is there.
    fn programs(&self, units: &[&str]) -> Vec<[Result<i32, String>; 2]> {
        let src = self.root.join("src");
        let image = write_image(&self.root, get_str(&self.summary, "overlay").unwrap());
        for entry in fs::read_dir(&src).unwrap() {
            let path = entry.unwrap().path();
            let to = image.join(path.file_name().unwrap());
            if !to.exists() {
                fs::copy(&path, to).unwrap();
            }
        }
        let build = |mut compiler: Command, dir: &Path| {
            let out = self.root.join("prog");
            compiler.args(["-std=c++20", "-I"]).arg(dir).args(units.iter().map(|u| dir.join(u)));
            let ended = compiler.arg("-o").arg(&out).output().unwrap();
            if !ended.status.success() {
                return Err(String::from_utf8_lossy(&ended.stderr).into_owned());
            }
            Ok(proc::program(out).status().unwrap().code().unwrap())
        };
        let before = [oracle::oracle().link()].into_iter().chain(gccs());
        let after = [oracle::oracle().link()].into_iter().chain(gccs());
        before.zip(after).map(|(b, a)| [build(b, &src), build(a, &image)]).collect()
    }

    /// Every compiler builds the program of `units` before and after, and it returns 0.
    fn same_program(&self, units: &[&str]) {
        for ends in self.programs(units) {
            assert_eq!(ends, [Ok(0), Ok(0)], "{}", self.said);
        }
    }
}

/// The program of `units` links and returns 0 before the move. After it, each linker finds
/// `twice` in two of them.
fn two_definitions(ran: &Ran, units: &[&str], twice: &str) {
    for [before, after] in ran.programs(units) {
        assert_eq!(before, Ok(0));
        let said = after.unwrap_err();
        let found = ["duplicate symbol", "multiple definition"].iter().any(|s| said.contains(s));
        assert!(found && said.contains(twice), "{said}");
    }
}

/// The one item of a run that publishes nothing: both classes, the file of the other one, and
/// a step for each way out.
fn clash(ran: &Ran, other: (&str, u64, u64)) {
    let list = ran.list();
    let [item] = items(&list) else { panic!("{list:?}") };
    assert_eq!(what(item), ["collision/declaration", "ownership_merge", "conflict", "refused"]);
    let both = [["legacy::Node", "subject", "moves"], ["neu::Node", "other", "read_only"]];
    assert_eq!(entities(item), both);
    assert!(strings(get_field(item, "readers").unwrap(), "first").is_empty(), "{item:?}");
    let steps: Vec<_> = steps(item).into_iter().map(|[step, line, _]| [step, line]).collect();
    let want = [[Some("rename"), Some(RENAME)], [Some("stay"), Some("stay legacy::Node")]];
    assert_eq!(steps, want);
    let (name, line, column) = other;
    let message = format!("ownership_merge: `neu::Node` is declared in {name} too");
    assert_eq!(get_str(item, "message"), Some(&*message));
    let at = get_field(item, "declaration").unwrap();
    let path = ran.root.join("src").join(name);
    assert_eq!(get_str(at, "file"), path.to_str());
    assert_eq!(["line", "column"].map(|key| get_u64(at, key)), [Some(line), Some(column)]);
    let text = file(&ran.root, "conflicts.txt");
    for line in [format!("declared at {}:{line}:{column}", path.display()), message] {
        assert!(text.contains(&format!("\n  {line}\n")), "{text}");
    }
}

/// Program 1. The library's unit has no owned file and no edit, and it is in the database.
#[test]
fn wp1129_a_class_that_a_unit_of_the_database_defines_is_an_item() {
    clash(&run("defined", &[("library.cc", LIBRARY)], &[], ""), ("library.cc", 1, 24));
}

/// Program 2. The remedy: one unit that includes the library's header. A declaration is enough.
#[test]
fn wp1129_a_unit_that_only_includes_the_header_of_the_library_is_enough() {
    let units = [("uses.cc", "#include \"library.h\"\n")];
    let ran = run("included", &units, &[("library.h", LIBRARY_H)], "");
    clash(&ran, ("library.h", 2, 24));
}

/// Program 3. The first step of the item. The line of the steps file is checked and edits nothing:
/// `slip rename` makes the edit, with the command that the item has.
#[test]
fn wp1129_the_rename_of_the_moving_class_ends_the_clash() {
    let units = [("library.cc", LIBRARY)];
    let ran = run("rename", &units, &[], "");
    let list = ran.list();
    let command = &get_field(&items(&list)[0], "resolutions").and_then(Value::as_array).unwrap()[0];
    let (code, said) = shell(&ran.root, get_str(command, "command").unwrap());
    assert_eq!(code, 0, "{said}");
    let [res, main] =
        ["res.h", "m.cpp"].map(|name| fs::read_to_string(ran.root.join("src").join(name)).unwrap());
    assert!(res.contains("struct Node_legacy {") && main.contains("legacy::Node_legacy::print"));
    let renamed = run("renamed", &units, &[("res.h", &res), ("m.cpp", &main)], RENAME);
    assert!(renamed.said.contains(&format!("checked: {RENAME}")), "{}", renamed.said);
    renamed.published(
        "namespace neu { struct Node_legacy { int print() const; }; \
         struct Graph_legacy { Node_legacy n; }; }",
    );
    renamed.same_program(&["m.cpp", "library.cc"]);
}

/// Program 4. No unit of the database declares the other class, so nothing tells of it. The
/// image is published, and with the library it does not link. Clang's linker says `duplicate
/// symbol: neu::Node::print() const`, and that of GCC says `multiple definition of
/// 'neu::Node::print() const'`.
#[test]
fn limit_wp1129_a_class_that_no_unit_of_the_database_declares_is_not_seen() {
    let ran = run("outside", &[], &[("library.cc", LIBRARY)], "");
    ran.published(MOVED);
    two_definitions(&ran, &["m.cpp", "library.cc"], "neu::Node::print() const");
    // Each command was read, so the run has nothing to say of one that was not.
    assert!(!ran.said.contains("were not read"), "{}", ran.said);
    assert_eq!(get_u64(&ran.summary, "not_read"), Some(0));
}

/// Program 4 with a shared library in the place of the unit. It links after the move too, and
/// the library calls the program's function: no linker says that two classes became one.
#[test]
fn limit_wp1129_a_shared_library_with_the_other_class_links_and_does_something_else() {
    let header = "#pragma once
namespace neu { struct Node { int print() const; }; int lib_value(); }
";
    let print = "#include \"lib.h\"\nint neu::Node::print() const { return 1; }\n";
    let value = "#include \"lib.h\"\nint neu::lib_value() { Node n; return n.print(); }\n";
    let main = "#include \"res.h\"
namespace neu { int lib_value(); }
int legacy::Node::print() const { return 0; }
int main() { return neu::lib_value(); }
";
    let more = [("lib.h", header), ("print.cc", print), ("value.cc", value), ("m.cpp", main)];
    let ran = run("shared", &[], &more, "");
    ran.published(MOVED);
    let src = ran.root.join("src");
    let library = src.join("libother.so");
    let mut compiler = oracle::oracle().link();
    compiler.args(["-std=c++20", "-shared", "-fPIC", "-I"]).arg(&src);
    compiler.args([src.join("print.cc"), src.join("value.cc")]).arg("-o").arg(&library);
    let built = compiler.output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    for ends in ran.programs(&["m.cpp", "libother.so"]) {
        assert_eq!(ends, [Ok(1), Ok(0)], "{}", ran.said);
    }
}

/// KNOWN GAP. The front end does not take the command of the library's unit, for its option.
/// Nothing reads what the unit declares, and its compiler says only that it reads no file that
/// the image changes. So the image is published, and does not link. The run says that it did
/// not read the command, and how many there are.
#[test]
fn gap_wp1129_a_refused_command_declares_the_other_class() {
    let own = [
        ("res.h", "#pragma once\nnamespace legacy { struct Node { int print() const; }; }\n"),
        (
            "m.cpp",
            "#include \"res.h\"
int legacy::Node::print() const { return 0; }
int main() { legacy::Node n; return n.print(); }
",
        ),
    ];
    let library = "namespace neu { struct Node { int print() const; }; }
int neu::Node::print() const { return 1; }
";
    let units = [("library.cc", library), ("start.s", ".text\n")];
    let lines = |ran: &Ran, commands: u64| {
        let line = format!(
            "slip: {commands} command(s) of the database were not read: \
             a clash with a name that they declare is not seen"
        );
        let not_read = ran.said.lines().filter(|l| l.contains("were not read")).count();
        (ran.said.lines().filter(|l| *l == line).count(), not_read)
    };
    let ran = run_flagged("refused", &units[..1], &own, "", &[], "-fopenmp");
    ran.published("namespace neu { struct Node { int print() const; }; }");
    assert_eq!(lines(&ran, 1), (1, 1), "{}", ran.said);
    assert_eq!(get_u64(&ran.summary, "not_read"), Some(1));
    two_definitions(&ran, &["m.cpp", "library.cc"], "neu::Node::print() const");

    // With a second one, of an assembler file. Clang does not say what it reads for that, so the
    // image is published only with the option, and the status says so.
    let option = format!("--allow-not-asked={}", oracle::oracle().as_command_word().display());
    let ran = run_flagged("refused-two", &units, &own, "", &[&option], "-fopenmp");
    assert_eq!(ran.code, 5, "{}", ran.said);
    let patch = fs::read_to_string(ran.root.join("final.patch")).unwrap();
    assert!(
        patch.contains("\n+namespace neu { struct Node { int print() const; }; }\n"),
        "{patch}"
    );
    assert_eq!(lines(&ran, 2), (1, 1), "{}", ran.said);
    assert_eq!(get_u64(&ran.summary, "not_read"), Some(2));

    // The line is of every run, also of one that compares no compiled code and asks no compiler.
    let records = ["--judged-control", "--records-only"];
    let ran = run_flagged("refused-records", &units, &own, "", &records, "-fopenmp");
    assert_eq!(lines(&ran, 2), (1, 1), "{}", ran.said);
    assert_eq!(get_u64(&ran.summary, "not_read"), Some(2));

    // Those that `--only` leaves out are in the line for that, and are not counted twice.
    let ran = run_flagged("refused-left", &units, &own, "", &["--only=m.cpp"], "-fopenmp");
    assert_eq!(lines(&ran, 2), (0, 0), "{}", ran.said);
    assert_eq!(get_u64(&ran.summary, "not_read"), Some(0));
    assert!(ran.said.contains("not compared: 2 reader(s) that --only"), "{}", ran.said);
}

/// KNOWN GAP, a wrong publication that WP-1137 owns. The front end does not take the command of
/// `library.cc`, and `--only` leaves it out, so its compiler is not asked which files it reads.
/// It reads `res.h`, which the image changes, and it does not compile after the move. Today the
/// image is published.
#[test]
fn gap_wp1129_only_leaves_out_a_refused_command_that_reads_a_changed_header() {
    let own = [
        ("res.h", "#pragma once\nnamespace legacy { struct Node { int print() const; }; }\n"),
        (
            "m.cpp",
            "#include \"res.h\"
int legacy::Node::print() const { return 0; }
int main() { legacy::Node n; return n.print(); }
",
        ),
    ];
    let library = "#include \"res.h\"\nint use() { legacy::Node n; return n.print(); }\n";
    let units = [("library.cc", library)];
    let ran = run_flagged("only-reads", &units, &own, "", &["--only=m.cpp"], "-fopenmp");
    ran.published("namespace neu { struct Node { int print() const; }; }");
    let line = "not compared: 1 reader(s) that --only or --limit leaves out; \
                a clash with what they declare is not seen";
    assert_eq!(ran.said.lines().filter(|l| *l == line).count(), 1, "{}", ran.said);
    for [before, after] in ran.programs(&["m.cpp", "library.cc"]) {
        assert_eq!(before, Ok(0));
        let said = after.unwrap_err();
        assert!(said.contains("library.cc:2:") && said.contains("legacy"), "{said}");
    }
}

/// KNOWN GAP. The other side is a namespace, and no list of a unit has one. The image is
/// published, and with the library it does not link. Clang's linker says `duplicate symbol:
/// neu::Node::f()`, and that of GCC says `multiple definition of 'neu::Node::f()'`.
#[test]
fn gap_wp1129_a_class_and_a_namespace_of_its_name() {
    let own = [
        ("res.h", "#pragma once\nnamespace legacy { struct Node { static int f(); }; }\n"),
        (
            "m.cpp",
            "#include \"res.h\"
int legacy::Node::f() { return 0; }
int main() { return legacy::Node::f(); }
",
        ),
    ];
    let units = [("library.cc", "namespace neu { namespace Node { int f() { return 1; } } }\n")];
    let ran = run("namespace", &units, &own, "");
    ran.published("namespace neu { struct Node { static int f(); }; }");
    // `library.cc` was read.
    assert_eq!(get_u64(&ran.summary, "not_read"), Some(0));
    two_definitions(&ran, &["m.cpp", "library.cc"], "neu::Node::f()");
}

/// Program 5. Control: overloads are two functions after the move too.
#[test]
fn wp1129_an_overload_of_the_destination_is_no_clash() {
    let units = [("over.cc", "namespace neu { int print(long) { return 1; } }\n")];
    let ran = run("overload", &units, &PRINT, "");
    ran.published("namespace neu { int print(int); }");
    ran.same_program(&["m.cpp", "over.cc"]);
    // The same function is one.
    let units = [("over.cc", "namespace neu { int print(int) { return 1; } }\n")];
    let ran = run("no-overload", &units, &PRINT, "");
    let list = ran.list();
    assert_eq!(items(&list).iter().map(|i| what(i)[1]).collect::<Vec<_>>(), ["ownership_merge"]);
}

/// Program 6. Control: a class of an unnamed namespace is another one in every unit.
#[test]
fn wp1129_a_class_of_an_unnamed_namespace_is_no_clash() {
    let units = [("unnamed.cc", "namespace neu { namespace { struct Node {}; } }\n")];
    let ran = run("unnamed", &units, &[], "");
    ran.published(MOVED);
    ran.same_program(&["m.cpp", "unnamed.cc"]);
}

/// Control: a function with internal linkage is another one in every unit, and its key alone
/// does not tell that.
#[test]
fn wp1129_a_function_with_internal_linkage_is_no_clash() {
    let text = "namespace neu { static int print(int) { return 1; } int other = print(1); }\n";
    let ran = run("static", &[("static.cc", text)], &PRINT, "");
    ran.published("namespace neu { int print(int); }");
    ran.same_program(&["m.cpp", "static.cc"]);
}

/// Program 7. What a unit that does not parse declares is not known. It is an item of its own and
/// nothing is published, at any number of judgments. The clash is listed once it parses.
#[test]
fn wp1129_a_unit_that_does_not_parse_holds_the_image_back() {
    let broken = LIBRARY.replace("return 1;", "return 1");
    for limit in ["1", "5"] {
        let units = [("library.cc", &*broken)];
        let limits = ["--judge-rounds", limit];
        let ran = run_with(&format!("broken-{limit}"), &units, &[], "", &limits);
        let list = ran.list();
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!(what(item), ["plan", "unit_not_parsed", "gap", "refused"]);
        let said = "this unit did not parse: library.cc:2:40: expected ';' after return statement";
        assert_eq!(get_str(item, "message"), Some(said));
    }
}

/// A run that leaves the unit out publishes nothing, and says what it does not see.
#[test]
fn wp1129_a_run_that_leaves_units_out_says_that_a_clash_with_them_is_not_seen() {
    let units = [("library.cc", LIBRARY)];
    for (tag, option) in [("only", "--only=m.cpp"), ("limit", "--limit=1")] {
        let ran = run_with(tag, &units, &[], "", &[option]);
        let stop = get_str(&ran.summary, "stop_reason");
        assert_eq!((ran.code, stop), (1, Some("incomplete_verification")), "{}", ran.said);
        let line = "not compared: 1 reader(s) that --only or --limit leaves out; \
                    a clash with what they declare is not seen";
        assert_eq!(ran.said.lines().filter(|l| *l == line).count(), 1, "{}", ran.said);
    }
}
