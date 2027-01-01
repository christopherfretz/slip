//! WP-952, `spec/landed/migrate/WP-952.md`: the steps file, with the renames that a
//! run checks and the refusals of the judge that someone accepts.
//!
//! No line accepts a reader whose compiled code no judge found equal in the run.
use super::conflict_list::{is_reason_after, record_kinds};
use super::emitted_images::{Compiler, clang, compiled_by, gccs};
use super::equal_undecided::{ENGINE, LADDERS, VALUES, asking, value, wrapper};
use super::one_pass::{ONE_PASS, by_compiler};
use super::skipped_includes::copy_tree;
use super::wp438_judge::run_text;
use super::wp463_ladders::rows;
use super::*;
use std::env;
use std::rc::Rc;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const CLANG_99: &str = "clang version 99.1.0";
const GCC_99: &str = "g++ (GCC) 99.1.0";

/// A program, and the directory in which it is run again and again.
struct Program<'a> {
    root: &'a Path,
    standard: &'a str,
    names: [&'a str; 2],
    main: String,
    files: Vec<(&'a str, String)>,
    /// More options of the run.
    options: Vec<&'a str>,
    /// Another version of the compiler compares, which `--allow-not-compiled` takes: it
    /// finds the reader equal, and that does not accept it.
    another: bool,
    compiler: Rc<Compiler>,
}

impl Program<'_> {
    /// The exit code and the output of a run with the lines `steps`.
    fn run(&self, steps: &str) -> (i32, String) {
        let rounds = self.root.join("rounds");
        let [from, to] = self.names;
        let mut options = vec!["--from", from, "--to", to];
        let has = |option| self.options.contains(&option);
        if self.another || [LADDERS, "--records-only", "--outcome-digest"].into_iter().any(has) {
            // `--site-ladders` is the other engine.
            options.extend((!has(LADDERS)).then_some(ENGINE));
        } else {
            options.extend(ONE_PASS);
        }
        let own = self.compiler.path.display();
        let allowed = format!("--allow-not-compiled={own}");
        let another = self.another.then(|| {
            let version = if self.compiler.name == "clang" { CLANG_99 } else { GCC_99 };
            wrapper(self.root, &self.compiler, "-fno-ident", Some(version))
        });
        let another = another.map(|path| format!("{own}={}", path.display()));
        if let Some(another) = &another {
            options.extend(["--compiler", another, &allowed]);
        }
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
    // That of an item of the digest is with the digest's rows.
    let evidence = get_field(item, "evidence").unwrap();
    let id = evidence.as_str().or_else(|| get_str(evidence, "id")).unwrap();
    format!("{word} {} {} \"{reason}\"\n", text(item, "id"), &id[..8])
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
        another: false,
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
        another: false,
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

const NOT_COMPARED: &str = "not compared: no judge of compiled code ran on it and found it equal";
const DIFFERS: &str = "not waivable: a row of the item differs, or is not shown to be equal";
const NOT_AVAILABLE: &str = "is not available: accepting a change needs a judge that answers per \
                             entity; this tool has none yet; nothing is published";

/// §3: the compiler of the command finds the reader equal, which accepts it, and a line
/// about it is stale. If another version of the compiler finds it equal the reader is
/// refused, and no line accepts it.
#[test]
fn wp952_a_row_that_is_only_not_certified_needs_no_line() {
    // It is about the comparison of the compiled code.
    let _judge = by_compiler();
    for standard in STANDARDS {
        let root = test_root(&format!("wp952-equal-{standard}"));
        let mut program = equal(&root, standard, "other");
        program.options.clear();
        program.another = true;
        let items = program.refused("");
        assert_eq!(items.len(), 3, "{items:?}");
        program.fails(&all("accept-change", &items), NOT_AVAILABLE);
        program.fails(&all("waive", &items), NOT_COMPARED);
        program.another = false;
        program.fails(&all("waive", &items), "stale");
        let (out, _) = program.published("");
        assert!(out.starts_with("moved 2/2, declared stays 0, waived 0\n"), "{out}");
        assert_eq!(program.values(), [7, 7]);
    }
}

/// §3: the item changed after someone looked at it, or it is none of the list. What the
/// run before published is gone.
#[test]
fn wp952_a_stale_line_publishes_nothing() {
    // It is about the comparison of the compiled code.
    let _judge = by_compiler();
    for standard in STANDARDS {
        let root = test_root(&format!("wp952-stale-{standard}"));
        let mut program = equal(&root, standard, "other");
        let lines = all("waive", &program.refused(""));
        program.options.clear();
        program.published("");
        program.options.push("--records-only");
        program.fails(
            "waive 0123456789abcdef 01234567 \"no such item\"\n",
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
    let first = "moved 2/2, declared stays 0, waived 0; 1 reader(s) accepted on the front end's \
                 reading alone; the command's compiler was not asked; decided by the outcome \
                 digest: 1 equal, 0 equal_in_core, 0 refused_over_records, 0 \
                 records_accept_digest_unknown";
    assert_eq!(out.lines().next(), Some(first), "{out}");
    let line = "waive 0123456789abcdef 01234567 \"left over\"\n";
    program.fails(line, "stale: the judge accepts every reader");
}

/// §3: a change that someone accepts by name is not published. The line is read, and the
/// run ends before a judgment, without what an earlier run published.
#[test]
fn wp952_a_row_that_differs_is_accepted_by_no_line() {
    // With the digest as judge no reader is found equal by a compiler, and the line fails
    // for that. The row that differs is in the item of the digest (WP-1084).
    for standard in STANDARDS {
        let root = test_root(&format!("wp952-differs-digest-{standard}"));
        let program = differing(&root, standard);
        let items = program.refused("");
        let kinds: Vec<_> = items.iter().map(|i| text(i, "kind")).collect();
        assert_eq!(kinds, ["digest_different"], "{items:?}");
        assert_eq!(record_kinds(&items[0]), ["DerivedChanged"], "{items:?}");
        assert!(get_str(&items[0], "evidence").is_none(), "{items:?}");
        program.fails(&all("waive", &items), NOT_COMPARED);
    }
    let _judge = by_compiler();
    for standard in STANDARDS {
        let root = test_root(&format!("wp952-differs-{standard}"));
        let program = differing(&root, standard);
        let items = program.refused("");
        assert_eq!(items.len(), 1, "{items:?}");
        program.fails(&all("waive", &items), DIFFERS);
        let sources = || ["m.cpp", "asks.h"].map(|f| fs::read(root.join("src").join(f)).unwrap());
        let before = sources();
        program.fails(&all("accept-change", &items), NOT_AVAILABLE);
        assert_eq!(sources(), before);
        // The form of the line is still asked for.
        let line = "accept-change 0123456789abcdef 01234567 \" \"\n";
        program.fails(line, "needs a reason that is not empty");
    }
}

/// §3: the front end records the same for both images, and GCC calls another function in
/// the second. Only the compiled comparison sees it. Where it says nothing, no line
/// accepts the reader. The mark of the comparison in a text of the program makes it say
/// nothing.
#[test]
fn wp952_equal_records_without_a_compared_outcome_are_no_waiver() {
    // digest accepts: see WP-1020.
    let _judge = by_compiler();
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
                program.fails(&all("accept-change", &items), NOT_AVAILABLE);
            }
        }
    }
}

/// §3: a refusal of the compiled comparison is accepted by no line, and one that comes
/// in the place of the rows that a line was written for makes the line stale.
#[test]
fn wp952_what_the_comparison_finds_different_is_not_waivable() {
    // digest accepts: see WP-1020.
    let _judge = by_compiler();
    for standard in STANDARDS {
        for compiler in gccs("a call that GCC resolves in another way").into_iter().map(Rc::new) {
            let root = test_root(&format!("wp952-compiled-{standard}-{}", compiler.name));
            let mut program = equal(&root, standard, "k");
            program.compiler = compiler;
            let before = all("waive", &program.refused(""));
            program.options.clear();
            let items = program.refused("");
            assert_eq!(items.iter().map(|i| text(i, "kind")).collect::<Vec<_>>(), ["compiled"]);
            program.fails(&all("waive", &items), NOT_COMPARED);
            program.fails(&all("accept-change", &items), NOT_AVAILABLE);
            program.fails(&before, "stale: the list has no such item");
        }
    }
}

/// `int a, b` record in which order two templates start. The bound of `q` changes that
/// order once `legacy::E` is in `acme`: the program returns 7 before and 50 after.
const ORDER_DEP: &str = "#pragma once\n\
    template <class T, class U> struct second { using type = U; };\n\
    inline int n = 7;\n\
    template <class T> struct S { static int v; };\n\
    template <class T> int S<T>::v = (n = sizeof(T) == 4 ? 50 : 7);\n\
    int hit(...);\n\
    template <class T> struct K {\n\
      static constexpr int *p = &S<typename second<T, long>::type>::v;\n\
      char c[p ? 1 : 2];\n\
    };\n\
    namespace acme { int hit(const K<int> &); }\n\
    struct B { };\n\
    constexpr int pik(const B &) { return 1; }\n\
    namespace acme { template <class T> constexpr int pik(const T &) { return 2; } }\n";
const ORDER: &str = "#include \"dep/dep.h\"\n\
    namespace legacy { struct E { int v; }; }\n\
    inline int q = sizeof(hit(legacy::E{}));\n\
    int *a = &S<int>::v;\n\
    int *b = &S<long>::v;\n\
    int z = sizeof(K<int>);\n\
    template <class T> int asks(T t) { BODY }\n\
    namespace legacy { struct F : B { int v; }; }\n\
    int other() { return asks(legacy::F{}); }\n\
    int main() { return n; }\n";

/// Another program of the names `legacy` and `acme` that `compiler` builds.
fn gnu<'a>(
    root: &'a Path,
    standard: &'a str,
    compiler: &Rc<Compiler>,
    (dep, main): (&str, String),
) -> Program<'a> {
    let mut program = differing(root, standard);
    program.names = ["legacy", "acme"];
    program.files = vec![("dep/dep.h", dep.to_owned())];
    program.main = main;
    program.compiler = Rc::clone(compiler);
    program
}

impl Program<'_> {
    /// No lines about the items publish the program: about all, about each alone, and
    /// about all that the list has after that.
    fn no_lines_publish(&self) {
        for another in [false, true] {
            let program = Program {
                names: self.names,
                main: self.main.clone(),
                files: self.files.clone(),
                options: self.options.clone(),
                compiler: Rc::clone(&self.compiler),
                another,
                ..*self
            };
            let first = program.refused("");
            let refuses = |lines: &str| {
                let (code, out) = program.run(lines);
                assert!(matches!(code, 1 | 3), "{lines}: {out}");
                program.nothing(&out);
            };
            for item in &first {
                refuses(&all("waive", std::slice::from_ref(item)));
            }
            refuses(&all("waive", &first));
            // The first line about a reader adds its other rows to the list.
            let more = program.items();
            assert!(more.len() >= first.len(), "{more:?}");
            program.fails(&all("waive", &more), "; nothing is published");
            program.fails(&all("accept-change", &more), NOT_AVAILABLE);
        }
    }
}

/// §3: verify rejects the reader for a row that differs, so the comparison is not in the
/// list, and what it finds is another start-up order.
#[test]
fn wp952_a_compiled_difference_beside_a_differing_row_is_not_published() {
    // It is about the comparison of the compiled code, and no line can name the item of
    // the digest.
    let _judge = by_compiler();
    for compiler in gccs("a start-up order").into_iter().map(Rc::new) {
        let root = test_root(&format!("wp952-order-{}", compiler.name));
        let main = ORDER.replace("BODY", "constexpr int v = pik(T{}); return v;");
        gnu(&root, "c++20", &compiler, (ORDER_DEP, main)).no_lines_publish();
    }
}

/// §3: the same where the comparison cannot compare.
#[test]
fn wp952_a_comparison_that_cannot_compare_is_not_published() {
    // It is about the comparison of the compiled code, and no line can name the item of
    // the digest.
    let _judge = by_compiler();
    for compiler in gccs("a start-up order").into_iter().map(Rc::new) {
        let root = test_root(&format!("wp952-cannot-{}", compiler.name));
        let main = ORDER.replace("BODY", "return pik(t);");
        gnu(&root, "c++20", &compiler, (ORDER_DEP, main)).no_lines_publish();
    }
}

/// §3: the image does not compile with the compiler of the command, and the front end
/// takes it: alone, and beside a row that differs.
#[test]
fn wp952_an_image_that_does_not_compile_is_not_waived() {
    // digest accepts: see WP-1020.
    let _judge = by_compiler();
    let dep = "#pragma once\n\
        struct X { explicit constexpr X() {} };\n\
        struct Y { };\n\
        struct B { };\n\
        constexpr int k(Y, const B &) { return 7; }\n\
        namespace legacy { }\n\
        namespace acme { constexpr int k(X, const B &) { return 9; } }\n\
        constexpr int pik(const B &) { return 1; }\n\
        namespace acme { template <class T> constexpr int pik(const T &) { return 2; } }\n";
    let main = "#include \"dep/dep.h\"\n\
        namespace legacy { struct E : B { int v; }; int g() { return 0; } }\n\
        template <class T> T &&dv();\n\
        template <class F, class A, class L, class = decltype(dv<F>()(dv<A>()))>\n\
        constexpr int can(L, int) { return 7; }\n\
        template <class F, class A, class L> constexpr int can(L, long) { return 50; }\n\
        constexpr auto t = [](auto x) -> decltype(k({}, x), char()) { return 0; };\n\
        int main() {\n\
          char a[([] { struct L { }; return can<decltype(t), legacy::E, L>(L{}, 0); }())];\n\
          static_assert(sizeof a == 7); return sizeof a + legacy::g();\n\
        }\n";
    let differs = "template <class T> int asks(T t) { return pik(t); }\n\
        namespace legacy { struct F : B { int v; }; }\n\
        int other() { return asks(legacy::F{}); }\n";
    for compiler in gccs("a call that GCC resolves in another way").into_iter().map(Rc::new) {
        let root = test_root(&format!("wp952-compile-{}", compiler.name));
        let mut program = gnu(&root, "c++17", &compiler, (dep, main.to_owned()));
        program.no_lines_publish();
        // The list has only rows that are equal in both images.
        let items = program.refused("");
        let kinds: Vec<_> = items.iter().map(|i| text(i, "kind")).collect();
        assert_eq!(kinds, ["DerivedIndeterminate"; 3]);
        let summary = fs::read_to_string(root.join("summary.json")).unwrap();
        assert!(summary.contains("image: does not compile: "), "{summary}");
        program.fails(&all("waive", &items), NOT_COMPARED);
        program.main += differs;
        program.no_lines_publish();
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
        // The reader of the first is also in the item of what its digest does not know
        // (WP-1092).
        for (tag, dep, main, classes, why) in [
            (
                "binds",
                pick,
                binds,
                &["collision/binding", "proof"][..],
                "a name is bound to another entity",
            ),
            (
                "again",
                taken,
                again,
                &["collision/declaration"],
                "a reader of the item does not parse",
            ),
        ] {
            let root = test_root(&format!("wp952-{tag}-{standard}"));
            let mut program = differing(&root, standard);
            program.files = vec![("dep/neu.h", dep.to_owned())];
            program.main = main.to_owned();
            let items = program.refused("");
            assert_eq!(items.iter().map(|i| text(i, "class")).collect::<Vec<_>>(), classes);
            if let [item, beside] = &items[..] {
                is_reason_after(beside, item);
            }
            program.fails(&all("waive", &items[..1]), &format!("not waivable: {why}"));
            program.fails(&all("waive", &items), &format!("not waivable: {why}"));
            program.fails(&all("accept-change", &items), NOT_AVAILABLE);
        }
    }
}

/// §1: the plan does not know of the lines, and it does of the policy.
#[test]
fn wp952_the_plan_id_is_that_of_the_policy_alone() {
    // It is about the comparison of the compiled code.
    let _judge = by_compiler();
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
    let (code, out) = program.run(&format!("{rename}stay legacy::g\n"));
    assert_eq!(code, 0, "{out}");
    assert!(out.starts_with("moved 1/2, declared stays 1, waived 0\n"), "{out}");
    let [basis, image] = plan();
    assert!(basis != without[0] && image != without[1]);
}

/// A program without other files, in which `old` moves to `neu`.
fn renaming<'a>(root: &'a Path, standard: &'a str, main: &str) -> Program<'a> {
    let mut program = differing(root, standard);
    program.files.clear();
    main.clone_into(&mut program.main);
    program
}

impl Program<'_> {
    /// Runs the command that a run with the line `step` prints, and takes over what it
    /// writes. The command.
    fn renames(&mut self, step: &str, why: &str) -> String {
        let out = self.fails(step, &format!("is not applied: {why} is still there; run\n"));
        let source = self.root.join("src/m.cpp");
        assert_eq!(fs::read_to_string(&source).unwrap(), self.main);
        let command = out.lines().find(|line| line.starts_with("slip rename ")).unwrap();
        let slip = Path::new(env!("CARGO_BIN_EXE_slip"));
        let path = env::join_paths(
            [slip.parent().unwrap().to_owned()]
                .into_iter()
                .chain(env::split_paths(&env::var_os("PATH").unwrap())),
        );
        let mut shell = proc::program(Path::new("/bin/sh"));
        let ran = shell.args(["-c", command]).env("PATH", path.unwrap()).output().unwrap();
        assert!(ran.status.success(), "{command}: {}", String::from_utf8_lossy(&ran.stderr));
        self.main = fs::read_to_string(&source).unwrap();
        for (path, text) in &mut self.files {
            *text = fs::read_to_string(self.root.join("src").join(path)).unwrap();
        }
        command.to_owned()
    }

    /// The run publishes and says that `step` was checked.
    fn checked(&self, step: &str) {
        let (out, summary) = self.published(step);
        let step = step.trim_end();
        assert!(out.contains(&format!("\nchecked: {step}\n")), "{out}");
        assert_eq!(strs(&summary, "renames_checked"), [step]);
    }

    /// The message has no command.
    fn without_command(&self, step: &str, why: &str) {
        let out = self.fails(step, why);
        assert!(!out.contains("slip rename --from"), "{out}");
    }
}

/// §2: a rename that was not done ends the run with the command that does it.
#[test]
fn wp952_a_rename_is_checked_and_not_done() {
    let main = "namespace old { int f() { return 3; } }\n\
                namespace old { struct f2x {}; }\n\
                int main() { return old::f(); }\n";
    for standard in STANDARDS {
        let root = test_root(&format!("wp952-rename it's-{standard}"));
        let mut program = renaming(&root, standard, main);
        // The kind decides which entity is meant.
        let why = "is not applied: there is no `old::f2`; nothing is called `old::f`";
        program.without_command("rename old::f f2 class\n", why);
        let why = "is not applied: there is no `old::g2`; nothing is called `old::g`";
        program.without_command("rename old::g g2\n", why);
        let steps = "rename old::f f2 function\n";
        let command = program.renames(steps, "`old::f`");
        assert!(command.contains(" --from old::f --to f2 --kind function --db "), "{command}");
        assert!(program.main.contains("int f2() { return 3; }"), "{}", program.main);
        program.checked(steps);
        assert_eq!(program.values(), [3, 3]);
    }
}

/// §2: the members of a class are asked too. The command renames the function, and then
/// the line holds.
#[test]
fn wp952_a_member_function_is_renamed_and_checked() {
    let main = "namespace old { struct S { int k() { return 0; } static int n; int d = 0; };\n\
                int S::n = 0; }\n\
                int main() { old::S s; return s.k() + old::S::n + s.d; }\n";
    let root = test_root("wp952-member");
    let mut program = renaming(&root, "c++17", main);
    // No record shows a data member, so none is called renamed, or still there.
    let why = "is not checkable: `old::S::d` can be a data member";
    program.without_command("rename old::S::d k\n", why);
    program.without_command("rename old::S::e d\n", "is not checkable: `old::S::e` can be a data");
    for (step, name) in [
        ("rename old::S::k m function\n", "`old::S::k`"),
        ("rename old::S::n r variable\n", "`old::S::n`"),
    ] {
        program.renames(step, name);
        program.checked(step);
    }
}

/// §2: `slip rename` takes a class (WP-944), so there is a command with the kind and
/// without it. The members follow.
#[test]
fn wp952_a_class_is_renamed_and_checked() {
    let main = "namespace old { struct S { S() {} int k() { return 3; } }; }\n\
                int main() { old::S s; return s.k(); }\n";
    for (tag, step) in [("kind", "rename old::S S2 class\n"), ("none", "rename old::S S2\n")] {
        for standard in STANDARDS {
            let root = test_root(&format!("wp952-class-{tag}-{standard}"));
            let mut program = renaming(&root, standard, main);
            program.renames(step, "`old::S`");
            assert!(program.main.contains("struct S2 { S2() {} int k()"), "{}", program.main);
            program.checked(step);
            assert_eq!(program.values(), [3, 3]);
        }
    }
}

/// WP-998: a namespace is renamed by its own `--kind`, which the command has when the
/// line has none. Its members follow. An empty one counts too.
#[test]
fn wp998_a_namespace_is_renamed_and_checked() {
    let full = "namespace old { namespace x { inline int z = 3; } }\n\
                namespace old { namespace x { inline int w = 0; } }\n\
                int main() { return old::x::z + old::x::w; }\n";
    let empty = "namespace old { namespace x { } inline int z = 3; }\n\
                 int main() { return old::z; }\n";
    for (tag, main, step) in [
        ("kind", full, "rename old::x y namespace\n"),
        ("none", full, "rename old::x y\n"),
        ("empty", empty, "rename old::x y\n"),
    ] {
        let root = test_root(&format!("wp998-space-{tag}"));
        let mut program = renaming(&root, "gnu++23", main);
        // Another kind means another entity.
        let why = "is not applied: there is no `old::y`; nothing is called `old::x`";
        program.without_command("rename old::x y function\n", why);
        let command = program.renames(step, "`old::x`");
        assert!(command.contains(" --from old::x --to y --kind namespace "), "{command}");
        assert_eq!(program.main, main.replace("namespace x", "namespace y").replace("::x", "::y"));
        program.checked(step);
        assert_eq!(program.values(), [3, 3]);
    }
}

/// §2: what still has the old name is found, whatever it is. `slip rename` does not take
/// these, so there is no command.
#[test]
fn wp952_every_kind_of_owned_declaration_with_the_old_name_is_still_there() {
    let y = "namespace old { inline int y = 0; }\nint main() { return old::y; }\n";
    let needs = |kind: &str| format!("needs: rename-kind (`slip rename` takes no {kind})");
    for (tag, main, line, why) in [
        ("enumerator", "namespace old { enum E { x }; }\n", "x y", needs("enumerator")),
        ("scoped", "namespace old { enum class E { x, y }; }\n", "E::x y", needs("enumerator")),
        ("alias", "namespace old { using x = int; }\n", "x y", needs("alias")),
        (
            "template",
            "namespace old { template <class T> struct x { }; }\n",
            "x y",
            needs("class template"),
        ),
        (
            "linkage",
            "namespace old { extern \"C\" { int x(int) { return 0; } } }\n",
            "x y function",
            needs("name with C linkage"),
        ),
        (
            "linkage-variable",
            "namespace old { extern \"C\" int x; }\n",
            "x y",
            needs("name with C linkage"),
        ),
        (
            "unnamed",
            "namespace old { namespace { int x = 0; } int h() { return x; } }\n",
            "x y",
            "for it is in an unnamed namespace".to_owned(),
        ),
        (
            "unnamed-kind",
            "namespace old { namespace { int x() { return 0; } } int h() { return x(); } }\n",
            "x y function",
            "for it is in an unnamed namespace".to_owned(),
        ),
    ] {
        let root = test_root(&format!("wp952-there-{tag}"));
        let program = renaming(&root, "c++17", &format!("{main}{y}"));
        let line = format!("rename old::{line}\n");
        let out = program.fails(&line, " is still there; ");
        assert!(out.contains("is not applied: `old::"), "{tag}: {out}");
        program.without_command(&line, &why);
    }
}

/// §2: an inline namespace can be left out of the name, and the command has it.
#[test]
fn wp952_a_name_through_an_inline_namespace_is_renamed_and_checked() {
    let main = "namespace old { inline namespace v1 { int f() { return 3; } } }\n\
                int main() { return old::f(); }\n";
    let root = test_root("wp952-inline");
    let mut program = renaming(&root, "c++17", main);
    let step = "rename old::f f2\n";
    let command = program.renames(step, "`old::f`");
    assert!(command.contains(" --from old::v1::f --to f2 --db "), "{command}");
    program.checked(step);
}

/// §2: only owned files count, for the old name and for the new one.
#[test]
fn wp952_a_rename_is_of_the_owned_files() {
    let root = test_root("wp952-owned");
    let dep = "#pragma once\nnamespace old { inline int f() { return 0; } }\n\
               namespace neu { inline int h() { return 0; } }\n";
    let main = "#include \"dep/x.h\"\nnamespace old { int f2() { return 0; } }\n\
                namespace neu { int g2() { return 0; } }\n\
                int main() { return old::f2() + neu::g2(); }\n";
    let mut program = renaming(&root, "c++17", main);
    program.files = vec![("dep/x.h", dep.to_owned())];
    // The old name is only in a file that the run does not edit.
    program.checked("rename old::f f2\n");
    program.without_command("rename old::e f\n", "there is no `old::f`");
    program.without_command("rename old::f2 g2 variable\n", "there is no `old::g2`");
    // The new name of the second is in the destination already.
    for line in ["old y", "neu::g g2 function", "std::x y"] {
        program.without_command(&format!("rename {line}\n"), "is not in the namespace of `--from`");
    }
}

/// §2: the old name is there and the new one too, and no record shows the old one. That is
/// not a rename that was done.
#[test]
fn wp952_a_declaration_without_a_record_is_not_checkable() {
    let lambda = "template <class T> auto x(T) -> decltype([] { return 0; }());";
    let place = "is not in the namespace of `--from`";
    let digest = "is indeterminate";
    for (tag, space, x, line, why) in [
        ("enumerator", "neu", "enum E { x };", "x y", place),
        ("linkage", "neu", "extern \"C\" int x();", "x y", place),
        ("member", "neu", "struct S { int x(); int y(); };", "S::x y function", place),
        ("union", "old", "static union { int x; int z; };", "x y", "can be a data member"),
        ("lambda", "old", &format!("struct S {{ {lambda} int y(); }};"), "S::x y function", digest),
    ] {
        let root = test_root(&format!("wp952-unrecorded-{tag}"));
        let main = format!(
            "namespace {space} {{ {x} int y(int) {{ return 0; }} }}\n\
             namespace old {{ int moves() {{ return 0; }} }}\n\
             int main() {{ return old::moves(); }}\n"
        );
        let program = renaming(&root, "c++20", &main);
        let out = program.fails(&format!("rename {space}::{line}\n"), "is not checkable: ");
        assert!(out.contains(why), "{tag}: {out}");
        program.without_command(&format!("rename {space}::{line}\n"), why);
    }
}

/// WP-1007 §4: the same where the extract refuses the unit for the declaration. The unit is an
/// item of the list, which says that the line could not be checked for it.
#[test]
fn wp1007_a_rename_of_what_the_extract_refuses_is_not_checked() {
    let main = "namespace old { struct S { template <class T> friend auto x(T, S) -> \
                decltype([] { return 0; }()) { return 0; } }; int y(int) { return 0; } }\n\
                namespace old { int moves() { return 0; } }\n\
                int main() { return old::moves(); }\n";
    let root = test_root("wp1007-unrecorded-friend");
    let [item] = &renaming(&root, "c++20", main).refused("rename old::x y\n")[..] else {
        panic!("not one item")
    };
    assert_eq!((text(item, "class"), text(item, "kind")), ("plan", "unit_unknown"));
    let why = "unit_unknown: ownership_unkeyed: made entity old::x at ";
    assert!(text(item, "message").starts_with(why), "{item:?}");
    let unchecked = "the lines of the steps file could not be checked for this reader";
    assert_eq!(text(item, "steps_file"), unchecked);
}

/// WP-1028 §2: the same where the front end does not parse the unit.
#[test]
fn wp1028_a_rename_of_what_a_unit_with_an_error_declares_is_not_checked() {
    let main = "namespace old { int x(); int z = nope; int y(int) { return 0; } }\n\
                namespace old { int moves() { return 0; } }\n\
                int main() { return old::moves(); }\n";
    let root = test_root("wp1028-unrecorded-diagnosed");
    let [item] = &renaming(&root, "c++20", main).refused("rename old::x y\n")[..] else {
        panic!("not one item")
    };
    assert_eq!((text(item, "class"), text(item, "kind")), ("plan", "unit_not_parsed"));
    let why = "m.cpp:1:34: use of undeclared identifier 'nope'";
    assert_eq!(text(item, "message"), format!("this unit did not parse: {why}"));
    let unchecked = "the lines of the steps file could not be checked for this reader";
    assert_eq!(text(item, "steps_file"), unchecked);
}

/// §1: a line that says no reason, and one in a run that writes no list.
#[test]
fn wp952_a_line_that_cannot_be_read_or_used_ends_the_run() {
    let root = test_root("wp952-lines");
    let mut program = equal(&root, "c++17", "other");
    let line = |reason: &str| format!("waive 0123456789abcdef 01234567 \"{reason}\"\n");
    program.fails(&line(" "), "needs a reason that is not empty");
    for (more, why) in [
        (&["--back-out"][..], "is not for a run with `--back-out`"),
        (&["--passes", "2"], "is not for a run with more than one of `--passes`"),
        (&[LADDERS], "needs `--judged-control`"),
    ] {
        program.options = more.to_vec();
        program.fails(&line("why"), &format!("`waive` in line 1 of the steps file {why}"));
    }
}

#[path = "steps_file/enumeration.rs"]
mod enumeration;
#[path = "steps_file/name_text.rs"]
mod name_text;
