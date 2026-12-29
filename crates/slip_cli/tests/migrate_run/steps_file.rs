//! WP-952, `spec/landed/migrate/WP-952.md`: the steps file, with the renames that a
//! run checks and the refusals of the judge that someone accepts.
use super::emitted_images::{Compiler, clang, compiled_by, gccs};
use super::equal_undecided::{ENGINE, VALUES, asking, value};
use super::skipped_includes::copy_tree;
use super::wp438_judge::run_text;
use super::wp463_ladders::rows;
use super::*;
use std::env;
use std::rc::Rc;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];

/// A program, and the directory in which it is run again and again.
struct Program<'a> {
    root: &'a Path,
    standard: &'a str,
    names: [&'a str; 2],
    main: String,
    files: Vec<(&'a str, String)>,
    /// More options of the run.
    options: Vec<&'a str>,
    /// Other builds than those of the database can use the files.
    open_world: bool,
    compiler: Rc<Compiler>,
}

impl Program<'_> {
    /// The exit code and the output of a run with the lines `steps`.
    fn run(&self, steps: &str) -> (i32, String) {
        let rounds = self.root.join("rounds");
        let [from, to] = self.names;
        let mut options = vec![ENGINE, "--from", from, "--to", to];
        options.extend((!self.open_world).then_some("--closed-world"));
        options.extend(["--rounds-dir", rounds.to_str().unwrap()]);
        options.extend(&self.options);
        let files: Vec<_> = self.files.iter().map(|(path, text)| (*path, &**text)).collect();
        let parse = (&options[..], self.standard);
        run_text(self.root, "40", &self.main, steps, &files, parse, |db| {
            compiled_by(db, self.compiler.path.to_str().unwrap());
        })
    }

    /// The items of the list of a run that ends with `conflicts`.
    fn refused(&self, steps: &str) -> Vec<Value> {
        let (code, out) = self.run(steps);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("conflicts: nothing is published; "), "{out}");
        self.nothing(&out);
        self.items()
    }

    fn items(&self) -> Vec<Value> {
        let list = fs::read(self.root.join("rounds/conflicts.json")).unwrap();
        rows(&json::parse(&list).unwrap(), "items").to_vec()
    }

    /// A line of the steps file cannot be applied: the run says `why`.
    fn fails(&self, steps: &str, why: &str) -> String {
        let (code, out) = self.run(steps);
        assert_eq!(code, 3, "{steps}: {out}");
        assert!(out.contains(why), "{steps}: {out}");
        self.nothing(&out);
        out
    }

    fn nothing(&self, out: &str) {
        for file in ["final.patch", "vfs.json"] {
            assert!(!self.root.join(file).exists(), "{out}");
        }
        assert!(!out.contains("moved 1/"), "{out}");
    }

    /// The run publishes. The output, and the summary.
    fn published(&self, steps: &str) -> (String, Value) {
        let (code, out) = self.run(steps);
        assert_eq!(code, 0, "{steps}: {out}");
        assert!(!self.root.join("rounds/conflicts.json").exists(), "{out}");
        let summary = json::parse(&fs::read(self.root.join("summary.json")).unwrap()).unwrap();
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{out}");
        (out, summary)
    }

    /// What the program returns before and after the published edits.
    fn values(&self) -> [i32; 2] {
        let [before, after] = ["src", "image"].map(|dir| self.root.join(dir));
        if after.exists() {
            fs::remove_dir_all(&after).unwrap();
        }
        copy_tree(&before, &after);
        let mut patch = proc::tool("patch");
        patch.args(["-s", "-p0", "-d"]).arg(&after);
        patch.arg("-i").arg(self.root.join("final.patch"));
        assert!(patch.status().unwrap().success());
        [before, after].map(|tree| value(&self.compiler, self.standard, &tree, "-O0"))
    }
}

fn text<'a>(item: &'a Value, key: &str) -> &'a str {
    get_str(item, key).unwrap()
}

/// The line that accepts `item`, with the first digits of its evidence.
fn line(word: &str, item: &Value, reason: &str) -> String {
    format!("{word} {} {} \"{reason}\"\n", text(item, "id"), &text(item, "evidence")[..8])
}

/// Verify cannot decide the row of `main`, which is equal in both images, and
/// nothing is compiled.
fn equal<'a>(root: &'a Path, standard: &'a str, name: &str) -> Program<'a> {
    let case = asking(
        "steps",
        name,
        "int g() { return 0; }",
        VALUES,
        "int main() { char a[ASK]; return sizeof a + legacy::g(); }\n",
    );
    let files = vec![("dep/dep.h", case.file("dep/dep.h").to_owned())];
    let main = case.file("m.cpp").to_owned();
    let options = vec!["--records-only"];
    Program {
        root,
        standard,
        names: ["legacy", "acme"],
        main,
        files,
        options,
        open_world: false,
        compiler: Rc::new(clang()),
    }
}

/// The program of WP-945: a template finds a better function after the move.
fn differing<'a>(root: &'a Path, standard: &'a str) -> Program<'a> {
    let dep = "#pragma once\nstruct B { };\nconstexpr int hit(const B &) { return 1; }\n\
               namespace neu { template <class T> constexpr int hit(const T &) { return 2; } }\n";
    let asks = "#pragma once\n#include \"dep/x.h\"\n\
                template <class T> int asks(T t) { return hit(t); }\n";
    let main = "#include \"asks.h\"\nnamespace old { struct E : B { int v; }; }\n\
                int main() { return asks(old::E{}) - 1; }\n";
    let files = vec![("dep/x.h", dep.to_owned()), ("asks.h", asks.to_owned())];
    let main = main.to_owned();
    Program {
        root,
        standard,
        names: ["old", "neu"],
        main,
        files,
        options: Vec::new(),
        open_world: false,
        compiler: Rc::new(clang()),
    }
}

/// The lines that accept every item.
fn all(word: &str, items: &[Value]) -> String {
    items.iter().map(|item| line(word, item, "equal code, reviewed")).collect()
}

fn states(items: &[Value]) -> Vec<&str> {
    items.iter().map(|item| text(item, "state")).collect()
}

/// The three counts of the summary, each with its readers and its items.
fn counts(summary: &Value) -> [[u64; 2]; 3] {
    let waived = get_field(summary, "waived").unwrap();
    ["waived_uncertified", "waived_unjudged", "waived_differing"].map(|name| {
        let count = get_field(waived, name).unwrap();
        ["readers", "items"].map(|of| get_u64(count, of).unwrap())
    })
}

const NOT_COMPARED: &str = "not waivable here: no outcome was compared";

/// §3: the compiled comparison finds the reader equal and does not accept it, for the
/// world is not closed. That is what `waive` is for.
#[test]
fn wp952_a_row_that_is_only_not_certified_is_waived() {
    for standard in STANDARDS {
        let root = test_root(&format!("wp952-equal-{standard}"));
        let mut program = equal(&root, standard, "other");
        program.options.clear();
        program.open_world = true;
        let items = program.refused("");
        assert_eq!(items.len(), 3, "{items:?}");
        program.fails(&all("accept-change", &items), "not waivable with `accept-change`");
        // 6: a reader with one more open row stays refused.
        let some = program.refused(&all("waive", &items[..2]));
        assert_eq!(states(&some), ["waived", "waived", "open"]);
        let (out, summary) = program.published(&all("waive", &items));
        assert!(out.starts_with("moved 2/2, declared stays 0, waived 1\n"), "{out}");
        assert!(out.contains("\nwaived_uncertified 1 reader(s), 3 item(s)\n"), "{out}");
        let line = out.lines().find(|line| line.contains("src/m.cpp:8:5: ")).unwrap();
        assert!(line.starts_with("waive "), "{line}");
        let end = "1 reader(s), equal by the compiled comparison: \"equal code, reviewed\"";
        assert!(line.ends_with(end), "{line}");
        assert_eq!(counts(&summary), [[1, 3], [0, 0], [0, 0]]);
        assert_eq!(program.values(), [7, 7]);
    }
}

/// §3: the item changed after someone looked at it, or it is none of the list. What the
/// run before published is gone.
#[test]
fn wp952_a_stale_line_publishes_nothing() {
    for standard in STANDARDS {
        let root = test_root(&format!("wp952-stale-{standard}"));
        let mut program = equal(&root, standard, "other");
        program.options.clear();
        program.open_world = true;
        let lines = all("waive", &program.refused(""));
        program.published(&lines);
        program.fails(
            &format!("{lines}waive 0123456789abcdef 01234567 \"no such item\"\n"),
            "stale: the list has no such item",
        );
        // Another constant in the function that the row is about, at the same place.
        let changed = program.main.replace("return 7;", "return 8;");
        assert_ne!(changed, program.main);
        program.main = changed;
        program.fails(&lines, "stale: the evidence of the item is `");
    }
}

/// §3: a run whose judge accepts every reader has no list, so a line is about nothing.
#[test]
fn wp952_a_line_without_a_refusal_is_stale() {
    let root = test_root("wp952-no-list");
    let mut program = equal(&root, "c++17", "other");
    program.options.clear();
    let (out, _) = program.published("");
    assert!(out.starts_with("moved 2/2, declared stays 0, waived 0\n"), "{out}");
    let line = "waive 0123456789abcdef 01234567 \"left over\"\n";
    program.fails(line, "stale: the judge accepts every reader");
}

/// §4: a change that someone accepts is in the first line. Verify writes a second
/// row, which the judge does not list for a reader that it rejects.
#[test]
fn wp952_a_row_that_differs_is_accepted_by_its_own_line() {
    for standard in STANDARDS {
        let root = test_root(&format!("wp952-differs-{standard}"));
        let program = differing(&root, standard);
        let items = program.refused("");
        assert_eq!(items.len(), 1, "{items:?}");
        program.fails(&all("waive", &items), "not waivable with `waive`");
        let items = program.refused(&all("accept-change", &items));
        assert_eq!(states(&items), ["waived", "open"]);
        let (out, summary) = program.published(&all("accept-change", &items));
        let at = root.join("src/asks.h").display().to_string() + ":3:43";
        let first = format!("moved 1/1, declared stays 0, waived 1, waived_differing 1: {at}\n");
        assert!(out.starts_with(&first), "{out}");
        assert_eq!(counts(&summary), [[0, 0], [0, 0], [1, 2]]);
        assert_eq!(program.values(), [0, 1]);
    }
}

/// §3 and §4: the front end records the same for both images, and GCC calls another
/// function in the second. Only the compiled comparison sees it. Where it says nothing,
/// `waive` is refused, and `accept-change` says that the program may change. The mark
/// of the comparison in a text of the program makes it say nothing.
#[test]
fn wp952_equal_records_without_a_compared_outcome_are_no_waiver() {
    for standard in STANDARDS {
        for compiler in gccs("a call that GCC resolves in another way").into_iter().map(Rc::new) {
            for compared in [false, true] {
                let tag = format!("wp952-gcc-{standard}-{}-{compared}", compiler.name);
                let root = test_root(&tag);
                let mut program = equal(&root, standard, "k");
                program.compiler = Rc::clone(&compiler);
                if compared {
                    program.options.clear();
                    program.main += "asm(\"# \\1\");\n";
                }
                let items = program.refused("");
                assert_eq!(items.len(), 3, "{items:?}");
                program.fails(&all("waive", &items), NOT_COMPARED);
                let (out, summary) = program.published(&all("accept-change", &items));
                let first = "moved 2/2, declared stays 0, waived 1, waived_unjudged 1: ";
                assert!(out.starts_with(first), "{out}");
                assert!(out.lines().next().unwrap().contains("src/m.cpp:8:5"), "{out}");
                assert!(out.contains("1 reader(s), no outcome was compared: \""), "{out}");
                assert_eq!(counts(&summary), [[0, 0], [1, 3], [0, 0]]);
                assert_eq!(program.values(), [7, 50]);
            }
        }
    }
}

/// §3: a refusal of the compiled comparison is accepted by no line, and one that comes
/// in the place of the rows that a line was written for makes the line stale.
#[test]
fn wp952_what_the_comparison_finds_different_is_not_waivable() {
    for standard in STANDARDS {
        for compiler in gccs("a call that GCC resolves in another way").into_iter().map(Rc::new) {
            let root = test_root(&format!("wp952-compiled-{standard}-{}", compiler.name));
            let mut program = equal(&root, standard, "k");
            program.compiler = compiler;
            let before = all("accept-change", &program.refused(""));
            program.options.clear();
            let items = program.refused("");
            assert_eq!(items.iter().map(|i| text(i, "kind")).collect::<Vec<_>>(), ["compiled"]);
            for word in ["waive", "accept-change"] {
                let why = "not waivable here: the compiled comparison refuses the item";
                program.fails(&all(word, &items), why);
            }
            program.fails(&before, "stale: the list has no such item");
        }
    }
}

/// §3: no line accepts a name that is bound to another entity, or a reader that does
/// not parse.
#[test]
fn wp952_a_collision_and_an_image_that_does_not_parse_are_not_waivable() {
    let pick = "#pragma once\nnamespace neu { inline int pick(char) { return 1; } }\n";
    let binds = "#include \"dep/neu.h\"\n\
                 namespace old { inline int pick(unsigned char) { return 2; } }\n\
                 int main() { char c = 0; return old::pick(c) - 2; }\n";
    let taken = "#pragma once\nnamespace neu { struct T { int v; }; }\n";
    let again = "#include \"dep/neu.h\"\nnamespace old { struct T {}; }\n\
                 int main() { old::T t; (void)t; }\n";
    for standard in STANDARDS {
        for (tag, dep, main, class, why) in [
            ("binds", pick, binds, "collision/binding", "a name is bound to another entity"),
            ("again", taken, again, "spelling", "a reader of the item does not parse"),
        ] {
            let root = test_root(&format!("wp952-{tag}-{standard}"));
            let mut program = differing(&root, standard);
            program.files = vec![("dep/neu.h", dep.to_owned())];
            program.main = main.to_owned();
            let items = program.refused("");
            assert_eq!(items.iter().map(|i| text(i, "class")).collect::<Vec<_>>(), [class]);
            for word in ["waive", "accept-change"] {
                program.fails(&all(word, &items), &format!("not waivable: {why}"));
            }
        }
    }
}

/// §1: the plan does not know of the lines, and it does of the policy.
#[test]
fn wp952_the_plan_id_is_that_of_the_policy_alone() {
    let root = test_root("wp952-plan-id");
    let mut program = equal(&root, "c++17", "other");
    program.options.clear();
    // The digest that has the policy, and that of the image that was judged.
    let plan = || {
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        let [round] = rows(&summary, "rounds") else { panic!("{summary:?}") };
        let mut control = round;
        for field in ["site_ladders", "judged_control", "control"] {
            control = get_field(control, field).unwrap();
        }
        [(round, "basis_id"), (control, "overlay")].map(|(of, id)| text(of, id).to_owned())
    };
    program.published("");
    let without = plan();
    // There is a `legacy::g` and no `legacy::f`, as after such a rename.
    let rename = "rename legacy::f g function\n";
    let (out, summary) = program.published(rename);
    assert_eq!(plan(), without);
    assert!(out.contains("\nchecked: rename legacy::f g function\n"), "{out}");
    assert_eq!(strs(&summary, "renames_checked"), ["rename legacy::f g function"]);
    // In an open world the image is another one. Its reader is refused, and lines accept it.
    program.open_world = true;
    let lines = all("waive", &program.refused(""));
    let without = plan();
    program.published(&format!("{rename}{lines}"));
    assert_eq!(plan(), without);
    let (code, out) = program.run(&format!("{rename}{lines}stay legacy::g\n"));
    assert_eq!(code, 0, "{out}");
    assert!(out.starts_with("moved 1/2, declared stays 1, waived 1\n"), "{out}");
    let [basis, image] = plan();
    assert!(basis != without[0] && image != without[1]);
}

/// §2: a rename that was not done ends the run with the command that does it.
#[test]
fn wp952_a_rename_is_checked_and_not_done() {
    let main = "namespace old { int f() { return 3; } }\n\
                namespace old { struct f2x {}; }\n\
                int main() { return old::f(); }\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp952-rename it's-{standard}"));
        let mut program = differing(&root, standard);
        program.files.clear();
        program.main = main.to_owned();
        let steps = "rename old::f f2 function\n";
        let out = program.fails(steps, "is not applied: `old::f` is still there; run\n");
        assert_eq!(fs::read_to_string(root.join("src/m.cpp")).unwrap(), main);
        // The kind decides which entity is meant.
        program.fails("rename old::f f2 class\n", "is not applied: there is no `old::f2`; run\n");
        let command = out.lines().find(|line| line.starts_with("slip rename ")).unwrap();
        assert!(command.contains(" --from old::f --to f2 --kind function --db "), "{command}");
        let slip = Path::new(env!("CARGO_BIN_EXE_slip"));
        let path = env::join_paths(
            [slip.parent().unwrap().to_owned()]
                .into_iter()
                .chain(env::split_paths(&env::var_os("PATH").unwrap())),
        );
        let mut shell = proc::program(Path::new("/bin/sh"));
        let ran = shell.args(["-c", command]).env("PATH", path.unwrap()).output().unwrap();
        assert!(ran.status.success(), "{command}: {}", String::from_utf8_lossy(&ran.stderr));
        program.main = fs::read_to_string(root.join("src/m.cpp")).unwrap();
        assert!(program.main.contains("int f2() { return 3; }"), "{}", program.main);
        let (out, summary) = program.published(steps);
        assert!(out.contains("\nchecked: rename old::f f2 function\n"), "{out}");
        assert_eq!(strs(&summary, "renames_checked"), ["rename old::f f2 function"]);
        assert_eq!(program.values(), [3, 3]);
    }
}

/// §1: a line that says no reason, and one in a run that writes no list.
#[test]
fn wp952_a_line_that_cannot_be_read_or_used_ends_the_run() {
    let root = test_root("wp952-lines");
    let mut program = equal(&root, "c++17", "other");
    let line = |reason: &str| format!("waive 0123456789abcdef 01234567 \"{reason}\"\n");
    program.fails(&line(" "), "needs a reason that is not empty");
    program.options.push("--back-out");
    program.fails(&line("why"), "`waive` in line 1 of the steps file is not for a run with");
}

mod zz_review;
