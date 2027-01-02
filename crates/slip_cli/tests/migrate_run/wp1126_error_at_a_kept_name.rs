//! WP-1126 (`spec/landed/migrate/WP-1126.md`, `spec/landed/migrate/WP-896.md` §2). A plain
//! name that the image finds ambiguous keeps its error, although the notes of the error
//! point to a declaration that moves. So its late spellings are tried. In each program
//! `legacy` moves to `neu`, which has an entity in the read-only `dep/dep.h`.
use std::collections::BTreeSet;

use super::conflict_list::{at, items, what};
use super::conflict_resolutions::{file, steps};
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::wp636_stays::same_value;
use super::wp1088_directive_under_the_judge::{OPTIONS, judgments};
use super::*;

/// A program: its name, `dep/dep.h`, `res.h` and `m.cpp`.
struct Program<'a> {
    tag: &'a str,
    dep: &'a str,
    res: &'a str,
    main: &'a str,
}

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
    summary: Value,
}

impl Program<'_> {
    /// One run with at most `rounds` judgments. The program returns 0 before, and after where
    /// something is published.
    fn run(&self, rounds: &str) -> Ran {
        self.run_with(rounds, "")
    }

    /// The same with the steps file `policy`.
    fn run_with(&self, rounds: &str, policy: &str) -> Ran {
        let step = if policy.is_empty() { "" } else { "-step" };
        let root = test_root(&format!("wp1126-{}-{rounds}{step}", self.tag));
        let out = root.join("rounds");
        let own = ["--from", "legacy", "--to", "neu", "--rounds-dir", out.to_str().unwrap()];
        let options = [&OPTIONS[..], &own].concat();
        let files = [("dep/dep.h", self.dep), ("res.h", self.res)];
        let parse = (&options[..], "c++20");
        let (code, said, summary) =
            run_to_end(&root, rounds, self.main, policy, &files, parse, |_| {});
        same_value("c++20", &root, &summary, 0);
        Ran { root, code, said, summary }
    }

    /// With five judgments the program is published after `judged`, and `m.cpp` gets `lines`.
    #[track_caller]
    fn publishes(&self, judged: u64, lines: &[&str]) -> Ran {
        let ran = self.run("5");
        assert_eq!((ran.code, judgments(&ran.summary)), (0, judged), "{}{}", ran.said, ran.list());
        let patch = ran.patch();
        for line in lines {
            assert!(patch.contains(&format!("\n+{line}\n")), "{line}\n{patch}");
        }
        ran
    }

    /// Nothing is published with `rounds` judgments.
    #[track_caller]
    fn refused(&self, rounds: &str) -> Ran {
        let ran = self.run(rounds);
        assert_eq!(ran.code, 1, "{}", ran.said);
        assert_eq!(get_str(&ran.summary, "stop_reason"), Some("conflicts"), "{}", ran.said);
        assert!(!ran.root.join("final.patch").exists(), "{}", ran.said);
        ran
    }
}

impl Ran {
    fn patch(&self) -> String {
        fs::read_to_string(self.root.join("final.patch")).unwrap_or_default()
    }

    fn list(&self) -> String {
        fs::read_to_string(self.root.join("rounds/conflicts.txt")).unwrap_or_default()
    }

    fn items(&self) -> Value {
        json::parse(file(&self.root, "conflicts.json").as_bytes()).unwrap()
    }

    /// The files of the program that any image of the run has another text for.
    fn edited(&self) -> BTreeSet<String> {
        let (store, src) = (self.root.join("store"), self.root.join("src"));
        let images = fs::read_dir(store.join("overlays")).unwrap();
        let store = Store::open(&store, Access::Shared).unwrap();
        let mut edited = BTreeSet::new();
        for image in images {
            let image = image.unwrap().path();
            let id = Digest::from_hex(image.file_stem().unwrap().to_str().unwrap()).unwrap();
            let raw = store.read_object(Object::Overlay, &id).unwrap().unwrap();
            for file in Overlay::from_bytes(&raw).unwrap().files {
                let path = PathBuf::from(String::from_utf8(file.path).unwrap());
                let post = store.read_blob(&file.post.content).unwrap().unwrap();
                if post != fs::read(&path).unwrap() {
                    edited.insert(path.strip_prefix(&src).unwrap().display().to_string());
                }
            }
        }
        edited
    }
}

/// `Value` is one class before the move, and two after it.
const AMBIGUOUS: Program<'static> = Program {
    tag: "ambiguous-plain-name",
    dep: "#pragma once\nnamespace neu { struct Value { int v = 0; }; }\n",
    res: "#pragma once\nnamespace legacy { namespace flow { struct Value { int w = 0; }; } }\n",
    main: "#include \"dep/dep.h\"
#include \"res.h\"
namespace {
using namespace legacy;
using namespace flow;
int f() { Value v; return v.w; }
}
int main() { return f(); }
",
};

/// A using-declaration of a class that moves, a directive for the class's namespace, and one
/// for the destination.
const DECLARED: Program<'static> = Program {
    tag: "edit-10-diagnostic",
    dep: "#pragma once\nnamespace neu { struct Ref { int v = 0; }; }\n",
    res: "#pragma once
namespace legacy { struct Diagnostic { int a = 0; }; namespace tooling { struct Diagnostic { int b = 0; }; } }
",
    main: "#include \"dep/dep.h\"
#include \"res.h\"
using namespace neu;
using namespace legacy::tooling;
using legacy::tooling::Diagnostic;
static Diagnostic make(Ref r) { Diagnostic d; d.b = r.v; return d; }
int main() { return make(Ref()).b; }
",
};

/// (1) One judgment is the first image, and no late spelling can be tried.
#[test]
fn wp1126_one_judgment_publishes_no_ambiguous_plain_name() {
    let ran = AMBIGUOUS.refused("1");
    assert_eq!(judgments(&ran.summary), 1, "{}", ran.said);
    let list = ran.items();
    let named = |item: &&Value| what(item)[1] == "sema_ambiguous_reference";
    let item = items(&list).iter().find(named).unwrap_or_else(|| panic!("{list:?}"));
    assert_eq!((at(item).0, at(item).1), ("m.cpp", 6), "{list:?}");
}

/// (2) The moved class has a field `w`, and the other class has none. So the qualified name
/// is the moved class.
#[test]
fn wp1126_an_ambiguous_plain_name_gets_the_path_of_the_class_that_moved() {
    AMBIGUOUS.publishes(2, &["int f() { neu::flow::Value v; return v.w; }"]);
}

/// (3) A function that moves, beside a class template of the destination.
#[test]
fn wp1126_a_moved_function_beside_a_class_template_gets_its_path() {
    let program = Program {
        tag: "edit-15-deref",
        dep: "#pragma once\nnamespace neu { template <typename T> struct deref { T t; }; }\n",
        res: "#pragma once
namespace legacy { struct Here { int h = 0; }; namespace transformer { inline int deref(const char *s) { return s[0] - 'x'; } } }
",
        main: "#include \"dep/dep.h\"
#include \"res.h\"
using namespace legacy;
using namespace transformer;
int main() { Here h; return deref(\"x\") + h.h; }
",
    };
    program.publishes(2, &["int main() { Here h; return neu::transformer::deref(\"x\") + h.h; }"]);
}

/// (4) A using-declaration in the global namespace, beside a directive for the destination.
/// The name finds the class through the declaration, so its path is `::`.
#[test]
fn wp1126_a_class_of_a_using_declaration_gets_its_path() {
    let main = DECLARED.main.replace("using namespace legacy::tooling;\n", "");
    let program = Program { tag: "using-declaration", main: &main, ..DECLARED };
    program.publishes(
        2,
        &["static ::Diagnostic make(Ref r) { ::Diagnostic d; d.b = r.v; return d; }"],
    );
}

/// The same for a name before `::`, and for a class that stays.
#[test]
fn wp1126_a_qualifier_and_a_class_that_stays_get_the_path_of_the_using_declaration() {
    let dep = "#pragma once\nnamespace neu { struct X {}; }\n";
    for (tag, from, class, main, line) in [
        (
            "qualifier",
            "legacy::tooling",
            "enum L { a, b };",
            "Diag::L level{};",
            "::Diag::L level{};",
        ),
        ("stays", "fixed", "int m;", "Diag level{};", "::Diag level{};"),
    ] {
        let res = format!(
            "#pragma once
namespace legacy {{ struct Diag {{ int n; }}; }}
namespace {from} {{ struct Diag {{ {class} }}; }}
"
        );
        let main = format!(
            "#include \"dep/dep.h\"
#include \"res.h\"
using namespace neu;
using {from}::Diag;
{main}
int main() {{ return 0; }}
"
        );
        Program { tag, dep, res: &res, main: &main }.publishes(2, &[line]);
    }
}

/// (4) A gap. A directive for the class's own namespace finds the class too, so the name has
/// a declaration that stays (the using-declaration) and one that moves (the class). No one
/// namespace is its path, and the plan has no late spelling for it. The step of the item is the
/// `stay` of a class (WP-1134).
#[test]
fn gap_wp1126_a_class_found_through_a_declaration_and_a_directive() {
    let ran = DECLARED.refused("5");
    assert_eq!(judgments(&ran.summary), 1, "{}", ran.said);
    let list = ran.items();
    for (item, column) in items(&list).iter().zip([8, 33]) {
        assert_eq!(what(item)[..2], ["spelling", "sema_ambiguous_reference"], "{list:?}");
        assert_eq!(at(item), ("m.cpp", 6, column), "{list:?}");
        assert!(rows(item, "tried").is_empty(), "{list:?}");
    }
}

/// (5) Control: both classes stay, so no note is at a unit that moves. It was published before.
#[test]
fn wp1126_a_name_whose_candidates_all_stay_is_published_as_before() {
    let program = Program {
        tag: "edit-14-json-value",
        dep: "#pragma once
namespace neu { struct Value { int a = 0; }; namespace json { struct Value { int b = 0; Value(int x) : b(x) {} }; } }
",
        res: "#pragma once\nnamespace legacy { struct Here { int h = 0; }; }\n",
        main: "#include \"dep/dep.h\"
#include \"res.h\"
using namespace legacy;
int f(Here h) {
  using namespace neu::json;
  return Value(h.h).b;
}
int main() { return f(Here()); }
",
    };
    program.publishes(2, &["  return neu::json::Value(h.h).b;"]);
}

/// (6) The places of one name step together (WP-896 §2), so 40 cost what one does.
#[test]
fn wp1126_forty_places_cost_no_more_judgments_than_one() {
    let (mut uses, mut want, mut sum) = (String::new(), Vec::new(), String::from("0"));
    for i in 0..40 {
        writeln!(uses, "int f{i}() {{ Value v; return v.w; }}").unwrap();
        want.push(format!("int f{i}() {{ neu::flow::Value v; return v.w; }}"));
        write!(sum, " + f{i}()").unwrap();
    }
    let main = AMBIGUOUS
        .main
        .replace("int f() { Value v; return v.w; }\n", &uses)
        .replace("return f();", &format!("return {sum};"));
    let program = Program { tag: "forty-places", main: &main, ..AMBIGUOUS };
    let want: Vec<_> = want.iter().map(String::as_str).collect();
    program.publishes(2, &want);
}

/// (7) The name is in the body of a macro of a read-only file. No spelling can be written
/// there, and no image has an edit in that file.
#[test]
fn wp1126_a_name_in_a_read_only_macro_body_is_refused_at_the_name() {
    let dep = format!("{}#define ZERO Value v; return v.w\n", AMBIGUOUS.dep);
    let main = AMBIGUOUS.main.replace("Value v; return v.w;", "ZERO;");
    let program = Program { tag: "read-only-macro", dep: &dep, main: &main, ..AMBIGUOUS };
    let ran = program.refused("5");
    let list = ran.items();
    // The second item is the variable that the refused declaration does not declare.
    let [item, _] = items(&list) else { panic!("{list:?}") };
    assert_eq!(what(item)[..2], ["spelling", "sema_ambiguous_reference"], "{list:?}");
    assert_eq!(at(item), ("dep.h", 3, 14), "{list:?}");
    assert!(rows(item, "tried").is_empty(), "{list:?}");
    assert_eq!(ran.edited(), BTreeSet::from(["m.cpp".to_owned(), "res.h".to_owned()]));
}

/// (8) The destination has the class already, so the move defines it twice. A plain use of it
/// is in the same image. The item is the collision.
#[test]
fn wp1126_a_class_that_is_defined_twice_is_still_a_collision() {
    for owned in [false, true] {
        let taken = "namespace neu { struct Value { int v = 0; }; }\n";
        let own = "namespace legacy { struct Value { int w = 0; }; }\n";
        let (dep, res) = if owned { ("", [taken, own].concat()) } else { (taken, own.to_owned()) };
        let main = AMBIGUOUS.main.replace("using namespace flow;\n", "");
        let program = Program {
            tag: if owned { "twice-owned" } else { "twice" },
            dep: &format!("#pragma once\n{dep}"),
            res: &format!("#pragma once\n{res}"),
            main: &main,
        };
        let ran = program.refused("5");
        let list = ran.items();
        // The use of the second class's field is an error that follows.
        let [item, rest @ ..] = items(&list) else { panic!("{list:?}") };
        assert_eq!(what(item)[..2], ["collision/declaration", "sema_redefinition"], "{list:?}");
        assert_eq!((at(item).0, at(item).1), ("res.h", 2 + u64::from(owned)), "{list:?}");
        assert!(rest.iter().all(|i| what(i)[0] != "collision/declaration"), "{list:?}");
    }
}

/// `h(0)` is ambiguous after the move, and under each late spelling too: `neu` has `h(long)`.
const UNCURED: Program<'static> = Program {
    tag: "uncured",
    dep: "#pragma once\nnamespace neu { inline int h(long) { return 1; } }\n",
    res: "#pragma once
namespace legacy { inline int h(unsigned long long) { return 2; } struct Keep { int k = 0; }; inline int other() { return 3; } }
",
    main: "#include \"dep/dep.h\"
#include \"res.h\"
using namespace neu;
int f() { legacy::Keep k; return h(0) + legacy::other() + k.k; }
int main() { return f() - 4; }
",
};

const STAY: &str = "stay legacy::h(unsigned long long)";

/// The one item of a list, which is at the call of `h`, and the lines of its steps. Each late
/// spelling is in it if the run had the judgments for them.
#[track_caller]
fn at_the_call(ran: &Ran, rounds: &str) -> Vec<String> {
    let list = ran.items();
    let [item] = items(&list) else { panic!("{list:?}") };
    assert_eq!(what(item)[..2], ["spelling", "sema_ovl_ambiguous_call"], "{list:?}");
    assert_eq!(at(item), ("m.cpp", 4, 34), "{list:?}");
    let tried = rows(item, "tried").iter().filter_map(|t| get_str(t, "spelling"));
    let all = ["h", "neu::h", "::neu::h"];
    let want = if rounds == "1" { &all[..1] } else { &all[..] };
    assert_eq!(tried.collect::<Vec<_>>(), want, "{list:?}");
    assert_eq!(judgments(&ran.summary), want.len() as u64, "{}", ran.said);
    let mut steps = steps(item);
    if rounds == "1" {
        // The two that were not tried (WP-1122).
        assert_eq!(steps.remove(0)[0], Some("rerun"), "{list:?}");
    }
    assert!(steps.iter().all(|[step, ..]| *step == Some("stay")), "{steps:?}");
    steps.iter().map(|[_, line, _]| line.unwrap().to_owned()).collect()
}

/// (9) No late spelling cures the error, or there is no judgment left for one. Then the error
/// is again of what its notes say: the item names the function that moves, with the step that
/// lets it stay. With the step the program is published.
#[test]
fn wp1126_an_error_that_no_spelling_cures_names_the_mover_and_its_stay() {
    for rounds in ["1", "5", "40"] {
        assert_eq!(at_the_call(&UNCURED.refused(rounds), rounds), [STAY], "{rounds}");
    }
    for rounds in ["5", "40"] {
        let ran = UNCURED.run_with(rounds, &format!("{STAY}\n"));
        assert_eq!((ran.code, judgments(&ran.summary)), (0, 1), "{}{}", ran.said, ran.list());
        let line = "\n+int f() { neu::Keep k; return h(0) + neu::other() + k.k; }\n";
        assert!(ran.patch().contains(line), "{}", ran.patch());
    }
}

/// (9) The same where the call found the function through a directive for the old root. The
/// call then has the path of the function that stays.
#[test]
fn wp1126_an_uncured_call_through_the_old_root_names_the_mover_and_its_stay() {
    let main = UNCURED
        .main
        .replace("namespace neu;", "namespace legacy;")
        .replace("legacy::other()", "other()")
        .replace("f() - 4", "f() - 5");
    let program = Program { tag: "uncured-old-root", main: &main, ..UNCURED };
    for rounds in ["5", "40"] {
        assert_eq!(at_the_call(&program.refused(rounds), rounds), [STAY], "{rounds}");
        let ran = program.run_with(rounds, &format!("{STAY}\n"));
        assert_eq!((ran.code, judgments(&ran.summary)), (0, 2), "{}{}", ran.said, ran.list());
        let line = "\n+int f() { neu::Keep k; return legacy::h(0) + other() + k.k; }\n";
        assert!(ran.patch().contains(line), "{}", ran.patch());
    }
}

/// (9) The notes are at two functions that move. Each has its step, and the program is
/// published with both.
#[test]
fn wp1126_an_uncured_error_with_two_movers_names_each() {
    let res =
        UNCURED.res.replace(" struct Keep", " inline int h(unsigned) { return 4; } struct Keep");
    let program = Program { tag: "uncured-two", res: &res, ..UNCURED };
    let lines = at_the_call(&program.refused("5"), "5");
    assert_eq!(lines, [STAY, "stay legacy::h(unsigned int)"]);
    let ran = program.run_with("5", &format!("{}\n", lines.join("\n")));
    assert_eq!((ran.code, judgments(&ran.summary)), (0, 1), "{}{}", ran.said, ran.list());
}

/// (10) With `--back-out` the function stays by itself, and the rest of its file moves.
#[test]
fn wp1126_an_uncured_error_lets_only_its_mover_stay_with_back_out() {
    let _back_out = back_out::back_out();
    let ran = Program { tag: "uncured-back-out", ..UNCURED }.run("5");
    assert_eq!(ran.code, 0, "{}{}", ran.said, ran.list());
    let patch = ran.patch();
    assert!(patch.contains("neu::other()"), "{patch}");
    assert!(patch.contains("legacy { inline int h(unsigned long long)"), "{patch}");
}
