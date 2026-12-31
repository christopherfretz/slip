//! Whole runs of a rename to a fresh name: the front end's records decide
//! every reader (`spec/landed/verify/WP-948.md`), and what is written is built
//! and run. Nothing here compares compiled code. Work package WP-957.

use slip_model::json::{self, Value};

use super::{Out, Tree, oracle, proc, run_bounded};

/// A reader in which the library asks a constraint of pointers: keys that the
/// front end leaves undecided and equal in both images.
pub const COMPARE: &str = "#include <compare>\n\
    bool less(const int *a, const int *b) { return std::compare_three_way{}(a, b) < 0; }\n";

const WHY: &str = "the front end has a fixed meaning for it: ";

pub type File<'a> = (&'a str, &'a str);

pub struct Run<'a> {
    pub name: &'a str,
    pub std: &'a str,
    pub files: &'a [File<'a>],
    /// Flags of the one command, beside the standard.
    pub flags: &'a str,
    pub rename: (&'a str, &'a str),
    /// More arguments of `slip rename`.
    pub more: &'a [&'a str],
    /// The database has a command that the plan leaves out.
    pub left_out: bool,
}

impl Default for Run<'_> {
    fn default() -> Self {
        Run {
            name: "",
            std: "c++23",
            files: &[],
            flags: "",
            rename: ("", ""),
            more: &[],
            left_out: false,
        }
    }
}

pub struct End {
    pub t: Tree,
    pub out: Out,
    report: Value,
    before: std::collections::BTreeMap<String, String>,
}

/// The report that a run left in `t`, or null.
pub fn report(t: &Tree) -> Value {
    std::fs::read(t.path("report.json")).map_or(Value::Null, |bytes| json::parse(&bytes).unwrap())
}

impl Run<'_> {
    pub fn end(&self) -> End {
        let t = Tree::new(&format!("wp957-{}", self.name));
        for (path, text) in self.files {
            t.write(path, text);
        }
        t.db(&["src/a.cpp"]);
        let db = t.read("cdb.json").replace("c++17", &format!("{}{}", self.std, self.flags));
        t.write("cdb.json", &db);
        if self.left_out {
            t.leave_out();
        }
        let before = t.snapshot();
        let plan = t.slip(&["plan", "--db", "cdb.json", "--store", "store"]);
        assert_eq!(plan.code(), Some(i32::from(self.left_out)), "{plan:?}");
        let id = plan.id("plan");
        let (from, to) = self.rename;
        let mut args = vec!["rename", "--plan", &id, "--from", from, "--to", to];
        args.extend(["--owned", "src", "--store", "store", "--report", "report.json", "--write"]);
        args.extend(self.more);
        let out = t.slip(&args);
        let report = report(&t);
        End { t, out, report, before }
    }

    /// Builds and links what the tree holds, as `m`.
    pub fn links(&self, t: &Tree) -> Out {
        let mut c = oracle::oracle().link();
        c.env("TMPDIR", t.path("")).current_dir(t.path(""));
        c.arg(format!("-std={}", self.std)).args(self.flags.split_whitespace());
        c.args(["-w", "-o", "m", "src/a.cpp"]);
        run_bounded(c)
    }

    /// Builds, links and runs what the tree holds: its exit status.
    fn runs(&self, t: &Tree) -> Option<i32> {
        let out = self.links(t);
        assert_eq!(out.code(), Some(0), "{}: {out:?}", self.name);
        run_bounded(proc::built(&t.path("m"))).code()
    }
}

impl End {
    /// The report's one row of the rule, for the one reader.
    #[track_caller]
    pub fn row(&self) -> &Value {
        let rows = self.report.get("fresh_name").and_then(Value::as_array);
        let rows = rows.unwrap_or_else(|| panic!("no row: {:?}", self.out));
        assert_eq!(rows.len(), 1, "{:?}", self.out);
        &rows[0]
    }

    pub fn keys(&self) -> u64 {
        self.row().get("keys").and_then(Value::as_u64).unwrap()
    }

    /// State, reason and name of one condition.
    pub fn condition(&self, word: &str) -> [&str; 3] {
        let c = self.row().get(word).unwrap();
        ["state", "why", "name"].map(|m| c.get(m).and_then(Value::as_str).unwrap_or_default())
    }

    /// How many findings of the report have equal digests and how many have
    /// others, and the causes of the equal ones.
    fn findings(&self) -> (usize, usize, Vec<&str>) {
        let groups = self.report.get("findings").and_then(|f| f.get("groups")).unwrap();
        let (equal, other): (Vec<_>, Vec<_>) = (groups.as_array().unwrap().iter())
            .partition(|g| g.get("pre").is_some_and(|d| Some(d) == g.get("post")));
        let causes = equal.iter().filter_map(|g| g.get("cause")?.as_str()).collect();
        (equal.len(), other.len(), causes)
    }

    #[track_caller]
    pub fn written(&self) {
        assert_eq!(self.out.code(), Some(0), "{:?}", self.out);
        assert_ne!(self.t.snapshot(), self.before, "{:?}", self.out);
    }

    /// The rule decided the one reader, and the count line has all its keys.
    #[track_caller]
    pub fn released(&self) {
        assert!(self.out.has_line("state verified_by_outcome"), "{:?}", self.out);
        let keys = self.keys();
        assert!(keys > 0, "{:?}", self.out);
        let line = format!("decided by records: 1, of which fresh_name: 1 readers, {keys} keys");
        assert!(self.out.stdout.lines().any(|l| l == line), "{:?}", self.out);
        for word in ["n1", "n2", "n3", "records"] {
            assert_eq!(self.condition(word), ["holds", "", ""], "{word} {:?}", self.out);
        }
    }

    /// No reader was decided by the records, and nothing is written.
    #[track_caller]
    pub fn unreleased(&self) {
        assert_eq!(self.out.code(), Some(1), "{:?}", self.out);
        assert!(!self.out.has_line("decided by records"), "{:?}", self.out);
        assert!(!self.out.has_line("written "), "{:?}", self.out);
        assert_eq!(self.t.snapshot(), self.before, "{:?}", self.out);
    }
}

impl Run<'_> {
    /// Released and written, and the program that was written returns what
    /// the one before did.
    #[track_caller]
    fn released(&self) -> End {
        let end = self.end();
        end.released();
        end.written();
        self.returns_the_same(&end);
        end
    }

    #[track_caller]
    fn returns_the_same(&self, end: &End) {
        let t = Tree::new(&format!("wp957-{}-before", self.name));
        for (path, text) in self.files {
            t.write(path, text);
        }
        let before = self.runs(&t);
        assert!(before.is_some_and(|code| code != 0), "{before:?}");
        assert_eq!(self.runs(&end.t), before, "{}", self.name);
    }
}

const CLASS: (&str, &str) = ("lib::TargetOptions", "Options2");

const DECLARED: &str = "namespace lib { struct TargetOptions { int a; }; }\n";

/// A class in a vector, beside a string; the program returns 9.
fn options(declared: &str) -> String {
    format!(
        "#include <string>\n#include <vector>\n{declared}\
         int sum(const std::vector<lib::TargetOptions> &v) {{\n  int n = 0;\n  \
         for (const lib::TargetOptions &o : v) n += o.a;\n  return n;\n}}\n\
         int main() {{\n  std::vector<lib::TargetOptions> v;\n  v.push_back({{3}});\n  \
         v.push_back({{4}});\n  std::string s = \"ab\";\n  \
         return sum(v) + static_cast<int>(s.size());\n}}\n"
    )
}

/// `more`, then a function of a namespace and a `main` that returns 4 by it.
fn called(more: &str) -> String {
    format!(
        "{COMPARE}{more}namespace old {{ struct S {{}}; int f(S) {{ return 4; }} }}\n\
         int main() {{ return f(old::S{{}}); }}\n"
    )
}

const F: (&str, &str) = ("old::f", "f2");

#[test]
fn wp957_a_class_in_a_reader_of_the_library_at_cxx23() {
    let text = options(DECLARED);
    let run =
        Run { name: "class", files: &[("src/a.cpp", &text)], rename: CLASS, ..Run::default() };
    let end = run.released();
    assert_eq!(end.t.read("src/a.cpp"), text.replace("TargetOptions", "Options2"));
}

/// At C++17 the patterns of the library decide the reader, as without the
/// rule, and the rule adds nothing.
#[test]
fn wp957_a_class_in_a_reader_of_the_library_at_cxx17() {
    let text = options(DECLARED);
    let files = [("src/a.cpp", text.as_str())];
    let run = Run { name: "class17", std: "c++17", files: &files, rename: CLASS, ..Run::default() };
    let end = run.end();
    assert!(end.out.has_line("state verified_by_outcome"), "{:?}", end.out);
    assert!(!end.out.has_line("decided by records"), "{:?}", end.out);
    assert_eq!(end.keys(), 0);
    end.written();
    run.returns_the_same(&end);
}

#[test]
fn wp957_a_class_whose_header_has_its_name() {
    let text = options("#include \"TargetOptions.h\"\n#include <TargetOptions.h>\n");
    let header = format!("#pragma once\n{DECLARED}");
    let files = [("src/a.cpp", text.as_str()), ("src/TargetOptions.h", header.as_str())];
    let run =
        Run { name: "header", files: &files, flags: " -Isrc", rename: CLASS, ..Run::default() };
    let end = run.released();
    // The header names stay: they are a file's.
    assert_eq!(end.t.read("src/a.cpp"), text.replace("lib::TargetOptions", "lib::Options2"));
}

#[test]
fn wp957_free_in_refuses_before_the_rule() {
    let more = ["--free-in", "neu"];
    let text = called("namespace neu { int f2(int); }\n");
    let files = [("src/a.cpp", text.as_str())];
    let end = Run { name: "taken", files: &files, rename: F, more: &more, ..Run::default() }.end();
    end.unreleased();
    assert!(end.out.has_line("refused name_taken 1"), "{:?}", end.out);
    assert_eq!(end.report, Value::Null, "nothing is verified");
    // Free there: the rule decides as without the option.
    let text = called("namespace neu { int f3(int); }\n");
    let files = [("src/a.cpp", text.as_str())];
    Run { name: "free", files: &files, rename: F, more: &more, ..Run::default() }.released();
}

/// The residue gate asks the plan, and a release does not open it.
#[test]
fn wp957_a_place_that_no_build_compiles() {
    let text = called("#ifdef NEVER\nint n = f(1);\n#endif\n");
    let files = [("src/a.cpp", text.as_str())];
    let run = Run { name: "whole", files: &files, rename: F, ..Run::default() };
    let end = run.released();
    assert!(end.out.has_line("renamed 2 places; 0 written unjudged; 1 left"), "{:?}", end.out);
    assert!(end.t.read("src/a.cpp").contains("int n = f(1);"));

    let end = Run { name: "left-out", left_out: true, ..run }.end();
    assert_eq!(end.out.code(), Some(1), "{:?}", end.out);
    assert!(end.out.has_line("residue not_compiled: "), "{:?}", end.out);
    assert!(end.out.stderr.contains("(residue 1) does not permit `--write`"), "{:?}", end.out);
    assert_eq!(end.t.snapshot(), end.before);
}

const DECLARED_F: &str = "namespace old { struct S {}; int f(S); }\nint x = f(old::S{});\n";

/// One finding of other digests beside the equal ones.
#[test]
fn wp957_keys_is_0_beside_an_unequal_finding() {
    let text = format!(
        "{COMPARE}{DECLARED_F}template <class T> struct W {{ using X = decltype(f(T())); }};\n\
         template <class T> concept C = requires {{ sizeof(W<T>); }};\nstatic_assert(C<old::S>);\n"
    );
    let files = [("src/a.cpp", text.as_str())];
    let end = Run { name: "unequal", files: &files, rename: F, ..Run::default() }.end();
    end.unreleased();
    let (equal, other, _) = end.findings();
    assert!(equal > 0 && other == 1, "{equal} {other} {:?}", end.out);
    assert_eq!(end.keys(), 0);
}

/// Every finding equal, every condition held, and one of another cause.
#[test]
fn wp957_keys_is_0_beside_a_finding_of_another_cause() {
    let text =
        format!("{COMPARE}{DECLARED_F}template <class T> void k(decltype([] {{ return 1; }}));\n");
    let files = [("src/a.cpp", text.as_str())];
    let end = Run { name: "cause", files: &files, rename: F, ..Run::default() }.end();
    end.unreleased();
    let (equal, other, causes) = end.findings();
    assert!(equal > 1 && other == 0, "{equal} {other} {:?}", end.out);
    let substitution = |c: &&&str| c.starts_with("unaccounted substitution/");
    let substitutions = causes.iter().filter(substitution).count();
    assert!(0 < substitutions && substitutions < causes.len(), "{causes:?}");
    assert_eq!(end.keys(), 0);
    for word in ["n1", "n2", "n3", "records"] {
        assert_eq!(end.condition(word)[0], "holds", "{word}");
    }
}

/// The bytes that `#embed` reads are data, and the same file included is
/// text with the new name.
#[test]
fn wp957_a_file_both_embedded_and_included() {
    let text = format!(
        "{COMPARE}namespace n {{ int zz(); }}\nint y = n::zz();\nconst char s[] = {{\n\
         #embed \"d.bin\"\n}};\nint\n#include \"d.bin\"\n;\n"
    );
    let files = [("src/a.cpp", text.as_str()), ("src/d.bin", "one")];
    let rename = ("n::zz", "one");
    let end = Run { name: "embed", files: &files, rename, ..Run::default() }.end();
    end.unreleased();
    assert_eq!(end.condition("n1"), ["fails", "a written name is no token of the rename", "one"]);
    let n1 = end.row().get("n1").unwrap();
    assert!(n1.get("file").and_then(Value::as_str).unwrap().ends_with("/src/d.bin"));
}

/// The front end's table has the name: nothing else speaks against it.
#[test]
fn wp957_a_name_with_a_fixed_meaning() {
    let text = format!("{COMPARE}{DECLARED_F}");
    for (name, from, to, fixed, class) in [
        ("main", "f", "main", "main", "SpecialDeclaration"),
        ("from", "await_ready", "f2", "await_ready", "TokenLess(AwaitReady)"),
        ("to", "f", "await_ready", "await_ready", "TokenLess(AwaitReady)"),
    ] {
        let text = text.replace("f(", &format!("{from}("));
        let files = [("src/a.cpp", text.as_str())];
        let from = format!("old::{from}");
        let end = Run { name, files: &files, rename: (&from, to), ..Run::default() }.end();
        end.unreleased();
        assert!(end.keys() > 0);
        let [state, why, of] = end.condition("n3");
        assert_eq!((state, of), ("fails", fixed), "{:?}", end.out);
        assert!(why.starts_with(WHY) && why.contains(class), "{why}");
        for word in ["n1", "n2", "records"] {
            assert_eq!(end.condition(word)[0], "holds", "{word}");
        }
    }
}

/// The table of this pin has no `swap`; the library writes it.
#[test]
fn wp957_a_name_that_the_library_writes() {
    let text = called("");
    let files = [("src/a.cpp", text.as_str())];
    let end =
        Run { name: "swap", files: &files, rename: ("old::f", "swap"), ..Run::default() }.end();
    end.unreleased();
    assert_eq!(end.condition("n3"), ["holds", "", ""]);
    assert_eq!(end.condition("n1")[0], "fails");
}

/// An operator is no subject of a rename: its name is no identifier.
#[test]
fn wp957_an_operator_is_no_subject() {
    let text = called("namespace old { struct S; int operator+(S, int); }\n");
    let files = [("src/a.cpp", text.as_str())];
    let rename = ("old::operator+", "plus");
    let end = Run { name: "operator", files: &files, rename, ..Run::default() }.end();
    assert_eq!(end.out.code(), Some(2), "{:?}", end.out);
    assert_eq!(end.t.snapshot(), end.before);
}

/// After the rename a member hides the function: the call would mean another
/// one, and compile. The spelling check fails, and so does N1.
#[test]
fn wp957_a_call_that_the_new_name_would_capture() {
    let text = format!(
        "{COMPARE}namespace old {{ struct S {{}}; int f(S) {{ return 5; }} }}\n\
         struct H {{ int f2(old::S) {{ return 6; }} int g() {{ return f(old::S{{}}); }} }};\n\
         int main() {{ return H().g(); }}\n"
    );
    let files = [("src/a.cpp", text.as_str())];
    let end = Run { name: "capture", files: &files, rename: F, ..Run::default() }.end();
    end.unreleased();
    assert!(end.out.has_line("spellings: passed 0, failed 1"), "{:?}", end.out);
    assert!(end.out.stdout.contains("found H::f2(old::S)"), "{:?}", end.out);
    assert_eq!(end.condition("n1")[0], "fails");
    assert_eq!(end.keys(), 0);
}

/// Known wrong, not wanted behaviour: the asm label of another declaration has
/// the mangled name of the function. The records have names and no symbols, so
/// the reader is accepted, and what is written does not link. At C++17 no key
/// is undecided, and the digests alone accept it.
#[test]
fn known_wrong_wp961_a_rename_of_a_function_that_a_label_names_does_not_link() {
    let text = "namespace old { struct S {}; int f(S) { return 4; } }\n\
         int other(old::S) __asm__(\"_ZN3old1fENS_1SE\");\n\
         int main() { return f(old::S{}) + other(old::S{}); }\n";
    for (std, more, decided) in [("c++17", "", false), ("c++23", COMPARE, true)] {
        let text = format!("{more}{text}");
        let name = format!("label-{std}");
        let files = [("src/a.cpp", text.as_str())];
        let run = Run { name: &name, std, files: &files, rename: F, ..Run::default() };
        let before = Tree::new(&format!("wp961-{name}-before"));
        before.write("src/a.cpp", &text);
        assert_eq!(run.runs(&before), Some(8), "{std}");
        let end = run.end();
        let state = if decided { "state verified_by_outcome" } else { "state verified" };
        assert!(end.out.has_line(state), "{std}: {:?}", end.out);
        assert_eq!(decided && end.keys() > 0, decided, "{std}: {:?}", end.out);
        end.written();
        let out = run.links(&end.t);
        assert_ne!(out.code(), Some(0), "{std}: {out:?}");
        assert!(out.stderr.contains("old::f(old::S)"), "{std}: {out:?}");
    }
}

/// Known wrong, as above: a variable has its name for its symbol, and an asm
/// label or an `asm` declaration names it, with no macro.
#[test]
fn known_wrong_wp961_a_rename_of_a_variable_that_an_asm_names_does_not_link() {
    for (name, asm) in [
        ("variable-label", "extern int other __asm__(\"counter\");"),
        ("variable-set", "__asm__(\".globl other\\n.set other, counter\"); extern int other;"),
    ] {
        let text = format!("{COMPARE}int counter = 3;\n{asm}\nint main() {{ return other; }}\n");
        let files = [("src/a.cpp", text.as_str())];
        let rename = ("counter", "counter2");
        let run = Run { name, files: &files, rename, ..Run::default() };
        let before = Tree::new(&format!("wp961-{name}-before"));
        before.write("src/a.cpp", &text);
        assert_eq!(run.runs(&before), Some(3), "{name}");
        let end = run.end();
        end.released();
        end.written();
        let out = run.links(&end.t);
        assert_ne!(out.code(), Some(0), "{name}: {out:?}");
        assert!(out.stderr.contains("counter"), "{name}: {out:?}");
    }
}
