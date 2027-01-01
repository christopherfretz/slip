//! WP-1122 (`spec/landed/migrate/WP-1122.md`). A name that the image refuses can have
//! spellings that the run did not come to, since its judgments ended. The item in the list
//! names them, and its first step is a run with more judgments. In each program `old` moves
//! to `neu`, which has an entity in the read-only `dep/neu.h`. With five judgments the name
//! is written with such a spelling, and the value that the program computes is the same.
use super::conflict_list::{items, strings};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::{report, rows};
use super::wp636_stays::same_value;
use super::wp1088_directive_under_the_judge::{OPTIONS, judgments};
use super::*;

const NO_SPELLING: &str = "tried: no spelling at this place";

/// A program: its name, `dep/neu.h` after the guard, `m.cpp` after its include, and others.
struct Program<'a> {
    tag: &'a str,
    dep: &'a str,
    main: &'a str,
    others: &'a [(&'a str, &'a str)],
}

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
    summary: Value,
}

impl Program<'_> {
    /// One run with at most `rounds` judgments. The program returns 0 before and after.
    fn run(&self, rounds: &str) -> Ran {
        let root = test_root(&format!("wp1122-{}-{rounds}", self.tag));
        let dep = format!("#pragma once\n{}", self.dep);
        let main = format!("#include \"dep/neu.h\"\n{}", self.main);
        let files = [&[("dep/neu.h", &*dep)], self.others].concat();
        let out = root.join("rounds");
        let own = ["--from", "old", "--to", "neu", "--rounds-dir", out.to_str().unwrap()];
        let options = [&OPTIONS[..], &own].concat();
        let parse = (&options[..], "c++23");
        let (code, said, summary) = run_to_end(&root, rounds, &main, "", &files, parse, |_| {});
        same_value("c++23", &root, &summary, 0);
        Ran { root, code, said, summary }
    }

    /// With five judgments it is published after `judged`, and the patch writes `lines`.
    #[track_caller]
    fn publishes(&self, judged: u64, lines: &[&str]) {
        let ran = self.run("5");
        assert_eq!((ran.code, judgments(&ran.summary)), (0, judged), "{}", ran.said);
        let patch = fs::read_to_string(ran.root.join("final.patch")).unwrap();
        for line in lines {
            assert!(patch.contains(&format!("\n+{line}\n")), "{line}\n{patch}");
        }
    }

    /// With one judgment nothing is published, and the one item has the spelling `left`.
    #[track_caller]
    fn names(&self, left: &str) {
        let ran = self.run("1");
        let list = ran.refused();
        let [item] = items(&list) else { panic!("{list:?}") };
        ran.goes_on(item, left);
        ran.counts(&list, 1);
    }
}

impl Ran {
    /// The list of a run that publishes nothing.
    #[track_caller]
    fn refused(&self) -> Value {
        assert_eq!(self.code, 1, "{}", self.said);
        assert!(!self.root.join("final.patch").exists(), "{}", self.said);
        json::parse(file(&self.root, "conflicts.json").as_bytes()).unwrap()
    }

    /// The item names the spelling `left`, and its first step is a run with more judgments.
    #[track_caller]
    fn goes_on(&self, item: &Value, left: &str) {
        assert_eq!(strings(item, "untried"), [left], "{item:?}");
        let steps = rows(item, "resolutions");
        assert_eq!(get_str(&steps[0], "step"), Some("rerun"), "{item:?}");
        let effect =
            format!("the search goes on with `{left}` at a `--judge-rounds` of at least 3");
        assert_eq!(get_str(&steps[0], "effect"), Some(&*effect));
        assert!(steps[1..].iter().all(|s| get_str(s, "step") == Some("stay")), "{item:?}");
        assert!(steps[1..].iter().all(|s| s.get("workaround").is_some()), "{item:?}");
        assert_eq!(item.get("step"), None);
        let text = file(&self.root, "conflicts.txt");
        let line = format!("  not tried: `{left}`");
        assert!(text.lines().any(|l| l == line), "{text}");
        assert!(text.lines().any(|l| l == format!("  > {effect}")), "{text}");
        if let Some(report) = get_str(item, "report") {
            assert!(report.lines().any(|l| l == line.trim_start()), "{report}");
            assert!(!report.contains(NO_SPELLING), "{report}");
        }
        // Nobody is asked to let something stay for it.
        assert_eq!(file(&self.root, "steps.proposed"), "");
    }

    /// The head of the list, its fields and the summary count the items.
    #[track_caller]
    fn counts(&self, list: &Value, count: u64) {
        assert_eq!(get_u64(list, "items_untried"), Some(count), "{list:?}");
        let control = report(&self.summary).get("judged_control").unwrap();
        let of_run = get_field(control, "conflicts").unwrap();
        assert_eq!(get_u64(of_run, "items_untried"), Some(count), "{control:?}");
        let text = file(&self.root, "conflicts.txt");
        let head = text.lines().find(|l| l.starts_with("items with a spelling not tried: "));
        let want =
            format!("items with a spelling not tried: {count} (a run with more judgments goes on)");
        assert_eq!(head, (count > 0).then_some(&*want), "{text}");
    }

    /// No item has a spelling that is left, or a step that goes on.
    #[track_caller]
    fn has_none_left(&self, list: &Value) {
        for item in items(list) {
            assert_eq!(strings(item, "untried"), [""; 0], "{item:?}");
            let steps = rows(item, "resolutions");
            assert!(steps.iter().all(|s| get_str(s, "step") != Some("rerun")), "{item:?}");
        }
        assert!(!file(&self.root, "conflicts.txt").contains("not tried"), "{list:?}");
        self.counts(list, 0);
    }
}

const HIDDEN: &str = "struct Err { int e; };\nnamespace neu { int str(Err); }\n";
const HIDDEN_USE: &str = "struct Set {};
static int str(Set) { return 4; }
namespace old {
struct D { int f() {
return str(Set{});
} };
}
";

/// (1) The new namespace hides a function of the global one.
#[test]
fn wp1122_a_hidden_global_function_names_its_path() {
    let main = format!("{HIDDEN_USE}int main() {{ return old::D{{}}.f() - 4; }}\n");
    let program = Program { tag: "hidden", dep: HIDDEN, main: &main, others: &[] };
    program.names("::str");
    program.publishes(2, &["return ::str(Set{});"]);
}

/// (2) The same where the function is found through a using-declaration.
#[test]
fn wp1122_a_hidden_using_declaration_names_its_path() {
    let program = Program {
        tag: "using",
        dep: "struct Big {};\nnamespace neu { int mag(Big); }\n",
        main: "namespace std1 { inline int mag(int v) { return v; } }
using std1::mag;
namespace old { inline int f() {
return mag(1);
} }
int main() { return old::f() - 1; }
",
        others: &[],
    };
    program.names("::mag");
    program.publishes(2, &["return ::mag(1);"]);
}

const VALUES: &str =
    "namespace neu { struct Value {}; namespace json { struct Value { int v; }; } }\n";
const VALUES_USE: &str = "namespace old { struct Moves { int n; }; }
using namespace neu::json;
using namespace old;
Value v{1};
";

/// (3) A class is ambiguous through the directive that names the destination now.
#[test]
fn wp1122_an_ambiguous_class_names_its_path() {
    let main = format!("{VALUES_USE}int main() {{ Moves m{{1}}; return v.v - m.n; }}\n");
    let program = Program { tag: "class", dep: VALUES, main: &main, others: &[] };
    program.names("neu::json::Value");
    program.publishes(2, &["neu::json::Value v{1};"]);
}

const DEREF: &str = "namespace neu { template <class T> struct deref; }\n";
const DEREF_USE: &str = "namespace old::tr { inline int deref(int v) { return v; } }
using namespace old;
using namespace old::tr;
";

/// (4) Two calls are ambiguous, and one trial writes both.
#[test]
fn wp1122_two_ambiguous_calls_are_written_in_one_trial() {
    let main = format!("{DEREF_USE}int main() {{\nint a = deref(1);\nreturn a - deref(1);\n}}\n");
    let program = Program { tag: "calls", dep: DEREF, main: &main, others: &[] };
    let ran = program.run("1");
    let list = ran.refused();
    for item in items(&list) {
        ran.goes_on(item, "neu::tr::deref");
    }
    ran.counts(&list, items(&list).len() as u64);
    program.publishes(2, &["int a = neu::tr::deref(1);", "return a - neu::tr::deref(1);"]);
}

/// (5) A using-declaration of the global namespace is ambiguous with a class that moves.
#[test]
fn wp1122_an_ambiguous_using_declaration_names_its_path() {
    let program = Program {
        tag: "declaration",
        dep: "namespace neu { struct X {}; }\n",
        main: "namespace old { struct Diag { int n; }; }
namespace old::tooling { struct Diag { enum L { a, b }; }; }
using namespace neu;
using old::tooling::Diag;
Diag::L level = Diag::b;
int main() { old::Diag d{1}; return level - d.n; }
",
        others: &[],
    };
    program.names("::Diag");
    program.publishes(2, &["::Diag::L level = ::Diag::b;"]);
}

/// (6) Three of them in three files: each item has the spelling of its own place, and one
/// trial writes all of them.
#[test]
fn wp1122_three_files_are_published_after_two_judgments() {
    let dep = format!("{HIDDEN}{VALUES}{DEREF}");
    let include = "#include \"dep/neu.h\"\n";
    let values = format!("{include}{VALUES_USE}int b() {{ Moves m{{1}}; return v.v - m.n; }}\n");
    let calls = format!("{include}{DEREF_USE}int c() {{\nreturn deref(1) - 1;\n}}\n");
    let main = format!(
        "{HIDDEN_USE}int b();\nint c();\nint main() {{ return old::D{{}}.f() - 4 + b() + c(); }}\n"
    );
    let others = [("b.cpp", &*values), ("c.cpp", &*calls)];
    let program = Program { tag: "three", dep: &dep, main: &main, others: &others };
    let ran = program.run("1");
    let list = ran.refused();
    assert_eq!(items(&list).len(), 3, "{list:?}");
    for item in items(&list) {
        let place = get_str(get_field(item, "place").unwrap(), "file").unwrap();
        let left = match place.rsplit('/').next().unwrap() {
            "m.cpp" => "::str",
            "b.cpp" => "neu::json::Value",
            "c.cpp" => "neu::tr::deref",
            other => panic!("{other}"),
        };
        ran.goes_on(item, left);
    }
    ran.counts(&list, 3);
    let lines = ["return ::str(Set{});", "neu::json::Value v{1};", "return neu::tr::deref(1) - 1;"];
    program.publishes(2, &lines);
}

/// (7) `::pick` is another function than the call had. The judge refuses it, and then no
/// spelling is left.
#[test]
fn wp1122_a_path_that_finds_another_function_is_not_offered_again() {
    let program = Program {
        tag: "another",
        dep: "namespace neu { inline int pick(char) { return 1; } }\n",
        main: "inline int pick(int) { return 5; }
namespace { int pick(unsigned char) { return 2; } }
namespace old { inline int f() { unsigned char c = 0; return pick(c); } }
int main() { return old::f() - 2; }
",
        others: &[],
    };
    program.names("::pick");
    for rounds in ["3", "5"] {
        let ran = program.run(rounds);
        let list = ran.refused();
        let [item] = items(&list) else { panic!("{list:?}") };
        let tried: Vec<_> =
            rows(item, "tried").iter().map(|t| get_str(t, "spelling").unwrap()).collect();
        assert_eq!(tried, ["pick", "::pick"], "{item:?}");
        ran.has_none_left(&list);
    }
}

/// (8) The function is found by the argument alone, and the plan has no other spelling for
/// such a call. The item says what it said before.
#[test]
fn wp1122_a_call_without_another_spelling_keeps_its_words() {
    let program = Program {
        tag: "argument",
        dep: "namespace lib { struct A {}; inline int pick(A) { return 3; } }
namespace neu { inline int pick(lib::A) { return 1; } }
",
        main: "namespace old { inline int f() { return pick(lib::A{}); } }
int main() { return old::f() - 3; }
",
        others: &[],
    };
    for rounds in ["1", "5"] {
        let ran = program.run(rounds);
        let list = ran.refused();
        ran.has_none_left(&list);
        let [item] = items(&list) else { panic!("{list:?}") };
        let report = get_str(item, "report").unwrap();
        assert_eq!(report.lines().last(), Some(NO_SPELLING), "{report}");
    }
}
