//! WP-1122 (`spec/landed/migrate/WP-1122.md`). A name that the image refuses can have
//! spellings that the run did not come to, since its judgments ended. The item in the list
//! names them, and its first step is a run with more judgments. In each program `old` moves
//! to `neu`, which has an entity in the read-only `dep/neu.h`. With five judgments the name
//! is written with such a spelling, and the value that the program computes is the same.
use std::collections::BTreeSet;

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

    /// With one judgment nothing is published, and `count` items have the spellings `left`.
    #[track_caller]
    fn names(&self, left: &[&str], count: usize) {
        let ran = self.run("1");
        let list = ran.refused();
        let of_place: Vec<_> = untried(&list).collect();
        assert_eq!(of_place.len(), count, "{list:?}");
        for item in of_place {
            ran.goes_on(item, left);
        }
        ran.counts(&list, count as u64);
    }
}

/// The items that have a spelling which was not tried.
fn untried(list: &Value) -> impl Iterator<Item = &Value> {
    items(list).iter().filter(|item| !strings(item, "untried").is_empty())
}

impl Ran {
    /// The list of a run that publishes nothing.
    #[track_caller]
    fn refused(&self) -> Value {
        assert_eq!(self.code, 1, "{}", self.said);
        assert!(!self.root.join("final.patch").exists(), "{}", self.said);
        json::parse(file(&self.root, "conflicts.json").as_bytes()).unwrap()
    }

    /// The item names the spellings `left`, and its first step is a run with more judgments.
    #[track_caller]
    fn goes_on(&self, item: &Value, left: &[&str]) {
        assert_eq!(strings(item, "untried"), left, "{item:?}");
        let steps = rows(item, "resolutions");
        assert_eq!(get_str(&steps[0], "step"), Some("rerun"), "{item:?}");
        let quoted: Vec<_> = left.iter().map(|text| format!("`{text}`")).collect();
        let (left, least) = (quoted.join(", "), 2 * left.len() + 1);
        let effect =
            format!("the search goes on with {left} at a `--judge-rounds` of at least {least}");
        assert_eq!(get_str(&steps[0], "effect"), Some(&*effect));
        assert!(steps[1..].iter().all(|s| get_str(s, "step") == Some("stay")), "{item:?}");
        assert!(steps[1..].iter().all(|s| s.get("workaround").is_some()), "{item:?}");
        assert_eq!(item.get("step"), None);
        let text = file(&self.root, "conflicts.txt");
        let line = format!("  not tried: {left}");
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
const HIDDEN_USE: &str = "namespace lib { struct Set {}; }
static int str(lib::Set) { return 4; }
namespace old {
struct D { int f() {
return str(lib::Set{});
} };
}
";

/// (1) The new namespace hides a function of the global one.
#[test]
fn wp1122_a_hidden_global_function_names_its_path() {
    let main = format!("{HIDDEN_USE}int main() {{ return old::D{{}}.f() - 4; }}\n");
    let program = Program { tag: "hidden", dep: HIDDEN, main: &main, others: &[] };
    program.names(&["::str"], 1);
    program.publishes(2, &["return ::str(lib::Set{});"]);
    // The limit that the step names is enough, and no smaller one is.
    assert_eq!(program.run("3").code, 0);
    // With two the search ends before its limit, and does not say that it tried all it has.
    let ran = program.run("2");
    let list = ran.refused();
    ran.goes_on(untried(&list).next().unwrap(), &["::str"]);
    ran.counts(&list, 1);
    let why = get_str(&list, "why_stopped").unwrap();
    assert!(why.starts_with("the half of the judgments of `--judge-rounds`"), "{why}");
}

/// The same with an argument of a global class. It finds the function that the new namespace
/// hides, so the first image has the call as it is.
#[test]
fn wp1122_a_global_argument_finds_the_hidden_function() {
    let program = Program {
        tag: "found",
        dep: HIDDEN,
        main: "struct Set {};
static int str(Set) { return 4; }
namespace old { struct D { int f() { return str(Set{}); } }; }
int main() { return old::D{}.f() - 4; }
",
        others: &[],
    };
    assert_eq!(program.run("1").code, 0);
    program.publishes(1, &["namespace neu { struct D { int f() { return str(Set{}); } }; }"]);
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
    program.names(&["::mag"], 1);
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
    program.names(&["neu::json::Value", "::neu::json::Value"], 1);
    program.publishes(2, &["neu::json::Value v{1};"]);
}

const DEREF: &str = "namespace neu { template <class T> struct deref; }\n";
const DEREF_USE: &str = "namespace old { struct W { int n; }; }
namespace old::tr { inline int deref(int v) { return v; } }
using namespace old;
using namespace old::tr;
";

/// (4) Two calls are ambiguous, and one trial writes both. Each has two errors.
#[test]
fn wp1122_two_ambiguous_calls_are_written_in_one_trial() {
    let calls = "int main() {\nW w{1};\nint a = deref(1);\nreturn a - deref(w.n);\n}\n";
    let main = format!("{DEREF_USE}{calls}");
    let program = Program { tag: "calls", dep: DEREF, main: &main, others: &[] };
    program.names(&["neu::tr::deref", "::neu::tr::deref"], 4);
    program.publishes(2, &["int a = neu::tr::deref(1);", "return a - neu::tr::deref(w.n);"]);
}

/// The same where nothing but a namespace is in `old`. Its directive is refused first, and the
/// calls are ambiguous only in the image that has another one. So the first list cannot name
/// their spellings, and it takes a judgment more.
#[test]
fn wp1122_a_directive_is_written_before_the_ambiguous_calls() {
    let main = "namespace old::tr { inline int deref(int v) { return v; } }
using namespace old;
using namespace old::tr;
int main() {
int a = deref(1);
return a - deref(1);
}
";
    let program = Program { tag: "directive", dep: DEREF, main, others: &[] };
    let ran = program.run("1");
    let list = ran.refused();
    let [item] = items(&list) else { panic!("{list:?}") };
    assert_eq!(get_str(item, "kind"), Some("parse_expected_namespace_name"));
    ran.has_none_left(&list);
    program.publishes(3, &["int a = neu::tr::deref(1);", "return a - neu::tr::deref(1);"]);
}

/// A name with a path that the search never writes: nothing is published at one judgment or at
/// five, and the list does not say that another run helps. The plan has the path, but the error
/// has a note at a declaration that moves, and is an error of that one (`Index::diagnostic` in
/// `blame.rs`). Only a callee is preferred to it. WP-1126 is about that, and turns these
/// programs to published.
#[track_caller]
fn no_judgment_reaches(tag: &str, dep: &str, main: &str) {
    let program = Program { tag, dep, main, others: &[] };
    for rounds in ["1", "5"] {
        let ran = program.run(rounds);
        let list = ran.refused();
        assert_eq!(judgments(&ran.summary), 1, "{tag}: {list:?}");
        let item = &items(&list)[0];
        assert_eq!(get_str(item, "kind"), Some("sema_ambiguous_reference"), "{tag}");
        assert!(get_str(item, "report").unwrap().ends_with(NO_SPELLING), "{item:?}");
        ran.has_none_left(&list);
    }
}

/// (5) GAP. A class that a using-declaration of the global namespace brings there is ambiguous
/// with one that moves. Its path is `::Diag`.
#[test]
fn gap_wp1126_a_using_declaration_of_a_class() {
    let dep = "namespace neu { struct X {}; }\n";
    no_judgment_reaches(
        "gap-qualifier",
        dep,
        "namespace old { struct Diag { int n; }; }
namespace old::tooling { struct Diag { enum L { a, b }; }; }
using namespace neu;
using old::tooling::Diag;
Diag::L level{};
int main() { return level; }
",
    );
    // It is the same for the class itself, and for one that does not move.
    no_judgment_reaches(
        "gap-class",
        dep,
        "namespace old { struct Diag { int n; }; }
namespace old::tooling { struct Diag { int m; }; }
using namespace neu;
using old::tooling::Diag;
Diag level{};
int main() { return level.m; }
",
    );
    no_judgment_reaches(
        "gap-stays",
        dep,
        "namespace old { struct Diag { int n; }; }
namespace fixed { struct Diag { int m; }; }
using namespace neu;
using fixed::Diag;
Diag level{};
int main() { return 0; }
",
    );
}

/// (4) GAP where the class template is defined. Then the call has the one error: in the
/// program above the template cannot make an object, and that second error is at the name.
#[test]
fn gap_wp1126_a_call_beside_a_defined_class_template() {
    no_judgment_reaches(
        "gap-defined",
        "namespace neu { template <class T> struct deref { T t; }; }\n",
        "namespace old { struct W { int n; }; }
namespace old::tr { inline int deref(int v) { return v; } }
using namespace old;
using namespace old::tr;
int main() { W w{1}; return deref(1) - w.n; }
",
    );
}

/// (6) Three of them in three files. Two of the names have one text, `deref`, and each item has
/// the spellings of its own place. One trial writes all of them.
#[test]
fn wp1122_three_files_are_published_after_two_judgments() {
    let dep = format!("{HIDDEN}{VALUES}{DEREF}");
    let include = "#include \"dep/neu.h\"\n";
    let values = format!("{include}{VALUES_USE}int b() {{ Moves m{{1}}; return v.v - m.n; }}\n");
    let calls = format!("{include}{DEREF_USE}int c() {{\nW w{{1}};\nreturn deref(1) - w.n;\n}}\n");
    let hidden = HIDDEN_USE.replace("str(", "deref(");
    let main = format!(
        "{hidden}int b();\nint c();\nint main() {{ return old::D{{}}.f() - 4 + b() + c(); }}\n"
    );
    let others = [("b.cpp", &*values), ("c.cpp", &*calls)];
    let program = Program { tag: "three", dep: &dep, main: &main, others: &others };
    let ran = program.run("1");
    let list = ran.refused();
    let mut files = BTreeSet::new();
    for item in untried(&list) {
        let place = get_str(get_field(item, "place").unwrap(), "file").unwrap();
        let file = place.rsplit('/').next().unwrap();
        let left: &[&str] = match file {
            "m.cpp" => &["::deref"],
            "b.cpp" => &["neu::json::Value", "::neu::json::Value"],
            "c.cpp" => &["neu::tr::deref", "::neu::tr::deref"],
            other => panic!("{other}"),
        };
        files.insert(file);
        ran.goes_on(item, left);
    }
    assert_eq!(files.len(), 3, "{list:?}");
    ran.counts(&list, untried(&list).count() as u64);
    let lines = [
        "return ::deref(lib::Set{});",
        "neu::json::Value v{1};",
        "return neu::tr::deref(1) - w.n;",
    ];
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
    program.names(&["::pick"], 1);
    for rounds in ["3", "5"] {
        let ran = program.run(rounds);
        let list = ran.refused();
        let [item] = items(&list) else { panic!("{list:?}") };
        let tried: Vec<_> =
            rows(item, "tried").iter().map(|t| get_str(t, "spelling").unwrap()).collect();
        assert_eq!(tried, ["pick", "::pick"], "{item:?}");
        ran.has_none_left(&list);
        // No spelling is left, so the list does not ask for more judgments.
        let why = get_str(&list, "why_stopped").unwrap();
        assert!(why.starts_with("each spelling that the search has"), "{rounds}: {why}");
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
