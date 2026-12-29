//! WP-952, `spec/landed/migrate/WP-952.md`: the steps file, with the renames that a
//! run checks and the refusals of the judge that someone accepts.
use super::emitted_images::{Compiler, clang, compiled_by, gccs};
use super::equal_undecided::{ENGINE, VALUES, asking, value};
use super::skipped_includes::copy_tree;
use super::wp438_judge::run_text;
use super::wp463_ladders::rows;
use super::*;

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
    compiler: Compiler,
}

impl Program<'_> {
    /// The exit code and the output of a run with the lines `steps`.
    fn run(&self, steps: &str) -> (i32, String) {
        let rounds = self.root.join("rounds");
        let [from, to] = self.names;
        let mut options = vec![ENGINE, "--closed-world", "--from", from, "--to", to];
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
    Program { root, standard, names: ["legacy", "acme"], main, files, options, compiler: clang() }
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
        compiler: clang(),
    }
}

/// The lines that accept every item.
fn all(word: &str, items: &[Value]) -> String {
    items.iter().map(|item| line(word, item, "equal code, reviewed")).collect()
}

/// §3: the reader is published, and the summary has each item with its reason.
#[test]
fn wp952_a_row_that_is_only_not_certified_is_waived() {
    for standard in ["c++17", "c++20", "c++23"] {
        let root = test_root(&format!("wp952-equal-{standard}"));
        let program = equal(&root, standard, "other");
        let items = program.refused("");
        assert_eq!(items.len(), 3, "{items:?}");
        program.fails(&all("accept-change", &items), "not waivable with `accept-change`");
        let (out, _) = program.published(&all("waive", &items));
        assert!(out.starts_with("moved 2/2, declared stays 0, waived 1\n"), "{out}");
        assert!(out.contains("waived_uncertified 1 reader(s), 3 item(s)"), "{out}");
        assert!(out.contains("src/m.cpp:8:5: DerivedIndeterminate: main()::<operands>"), "{out}");
        assert!(out.contains(": \"equal code, reviewed\""), "{out}");
        assert_eq!(program.values(), [7, 7]);
    }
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
        let states: Vec<_> = items.iter().map(|item| text(item, "state")).collect();
        assert_eq!(states, ["waived", "open"]);
        let (out, _) = program.published(&all("accept-change", &items));
        assert!(
            out.starts_with("moved 1/1, declared stays 0, waived 1, waived_differing 1: "),
            "{out}"
        );
        assert_eq!(program.values(), [0, 1]);
    }
}

/// A known limit: the front end records the same for both images, and GCC
/// calls another function in the second. Only the compiled comparison sees it. With
/// `--records-only` nothing asks it, so `waive` publishes a wrong program.
#[test]
fn wp952_known_limit_without_the_comparison_a_waiver_can_publish_another_program() {
    for standard in STANDARDS {
        for compiler in gccs("a call that GCC resolves in another way") {
            let root = test_root(&format!("wp952-gcc-{standard}-{}", compiler.name));
            let mut program = equal(&root, standard, "k");
            program.compiler = compiler;
            let items = program.refused("");
            program.published(&all("waive", &items));
            assert_eq!(program.values(), [7, 50]);
            program.options.clear();
            let items = program.refused("");
            assert_eq!(items.iter().map(|i| text(i, "kind")).collect::<Vec<_>>(), ["compiled"]);
            program.fails(&all("waive", &items), "not waivable here");
        }
    }
}
