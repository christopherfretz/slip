//! WP-1134 (`spec/landed/migrate/WP-1134.md`). An error whose notes name a declaration that
//! moves has the step that lets it stay, also where the name of the error has no late spelling.
//! In each program `legacy` moves to `neu`, which has an entity in the read-only `dep/dep.h`.
use super::conflict_list::{at, entities, items, what};
use super::conflict_resolutions::{file, steps};
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::wp636_stays::same_value;
use super::wp1088_directive_under_the_judge::{OPTIONS, judgments};
use super::*;

/// A program: its name, `dep/dep.h`, `res.h` and `m.cpp`. It returns 0.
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
    /// One run with at most `rounds` judgments and the steps file `policy`. What is published
    /// returns 0 too, with each compiler.
    fn run(&self, rounds: &str, policy: &str) -> Ran {
        let step = if policy.is_empty() { "" } else { "-step" };
        let root = test_root(&format!("wp1134-{}-{rounds}{step}", self.tag));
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

    /// Nothing is published with `rounds` judgments and the steps file `policy`.
    #[track_caller]
    fn refused(&self, rounds: &str, policy: &str) -> Ran {
        let ran = self.run(rounds, policy);
        assert_eq!(ran.code, 1, "{}", ran.said);
        assert_eq!(get_str(&ran.summary, "stop_reason"), Some("conflicts"), "{}", ran.said);
        assert!(!ran.root.join("final.patch").exists(), "{}", ran.said);
        ran
    }

    /// The program is published with the steps file `policy`.
    #[track_caller]
    fn published(&self, rounds: &str, policy: &str) -> String {
        let ran = self.run(rounds, policy);
        assert_eq!(ran.code, 0, "{}{}", ran.said, ran.list());
        fs::read_to_string(ran.root.join("final.patch")).unwrap()
    }
}

impl Ran {
    fn list(&self) -> String {
        fs::read_to_string(self.root.join("rounds/conflicts.txt")).unwrap_or_default()
    }

    fn items(&self) -> Value {
        json::parse(file(&self.root, "conflicts.json").as_bytes()).unwrap()
    }
}

/// The step and the line of each step of an item.
fn lines(item: &Value) -> Vec<(&str, &str)> {
    let all = steps(item).into_iter();
    all.map(|[step, line, _]| (step.unwrap(), line.unwrap_or_default())).collect()
}

const H: &str = "stay legacy::h(unsigned long long)";
const DEP: &str = "#pragma once\nnamespace neu { inline int h(long) { return 1; } }\n";

/// `h(0)` finds the function that moves through a using-declaration in the block. After the move
/// that names the function of the destination too.
const DECLARED: Program<'static> = Program {
    tag: "declared",
    dep: DEP,
    res: "#pragma once
namespace legacy { inline int h(unsigned long long) { return 2; } struct Keep { int k = 0; }; }
",
    main: "#include \"dep/dep.h\"
#include \"res.h\"
namespace app { int f() { using legacy::h; legacy::Keep k; return h(0) + k.k; } }
int main() { return app::f() - 2; }
",
};

/// The call is in the body of a macro.
const IN_A_MACRO: Program<'static> = Program {
    tag: "macro",
    dep: DEP,
    res: "#pragma once
namespace legacy { inline int h(unsigned long long) { return 2; } struct Keep { int k = 0; }; }
#define CALL() h(0)
",
    main: "#include \"dep/dep.h\"
#include \"res.h\"
using namespace neu;
int f() { legacy::Keep k; return CALL() + k.k; }
int main() { return f() - 1; }
",
};

/// The one item of the list is the ambiguous call in `file`, at `line` and `column`, and has
/// these steps.
#[track_caller]
fn one_call(ran: &Ran, place: (&str, u64, u64), want: &[(&str, &str)]) {
    let list = ran.items();
    let [item] = items(&list) else { panic!("{list:?}") };
    assert_eq!(what(item)[..2], ["spelling", "sema_ovl_ambiguous_call"], "{list:?}");
    assert_eq!(at(item), place, "{list:?}");
    assert!(rows(item, "untried").is_empty(), "{list:?}");
    assert_eq!(lines(item), want, "{list:?}");
    assert_eq!(item.get("step").is_some(), want.is_empty(), "{list:?}");
    assert_eq!(judgments(&ran.summary), 1, "{}", ran.said);
}

/// (1) The name in the using-declaration is the one that the move writes, so the call has no
/// late spelling. The item names the function that moves and its `stay`, and with that line the
/// program is published.
#[test]
fn wp1134_a_call_through_a_declaration_in_a_block_has_the_stay_of_its_mover() {
    for rounds in ["1", "5"] {
        one_call(&DECLARED.refused(rounds, ""), ("m.cpp", 3, 67), &[("stay", H)]);
        let patch = DECLARED.published(rounds, &format!("{H}\n"));
        let line =
            "\n+namespace app { int f() { using legacy::h; neu::Keep k; return h(0) + k.k; } }\n";
        assert!(patch.contains(line), "{patch}");
    }
}

/// (2) The same for a call in the body of a macro of an owned file.
#[test]
fn wp1134_a_call_in_a_macro_body_has_the_stay_of_its_mover() {
    for rounds in ["1", "5"] {
        one_call(&IN_A_MACRO.refused(rounds, ""), ("res.h", 3, 16), &[("stay", H)]);
        let patch = IN_A_MACRO.published(rounds, &format!("{H}\n"));
        assert!(patch.contains("\n+int f() { neu::Keep k; return CALL() + k.k; }\n"), "{patch}");
    }
}

/// (3) The name finds `legacy::tooling::Diagnostic` through a using-declaration and a directive,
/// and after the move `neu::Diagnostic` through the other directive. Both classes move, so each
/// has its step. That of the first one cures nothing, and the next list has the step of the other
/// one alone: a class that stays has none. With that line the program is published.
#[test]
fn wp1134_an_ambiguous_class_has_the_stay_of_each_class_that_moves() {
    let program = Program {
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
    let [found, other] = ["stay legacy::tooling::Diagnostic", "stay legacy::Diagnostic"];
    for (policy, want) in [
        (String::new(), &[("stay", found), ("stay", other)][..]),
        (found.into(), &[("stay", other)]),
    ] {
        let ran = program.refused("5", &policy);
        let list = ran.items();
        let [first, second, rest @ ..] = items(&list) else { panic!("{list:?}") };
        for (item, column) in [(first, 8), (second, 33)] {
            assert_eq!(what(item)[..2], ["spelling", "sema_ambiguous_reference"], "{list:?}");
            assert_eq!(at(item), ("m.cpp", 6, column), "{list:?}");
            assert_eq!(lines(item), want, "{list:?}");
        }
        // The errors that follow have no notes.
        assert!(rest.iter().all(|item| lines(item).is_empty()), "{list:?}");
    }
    let patch = program.published("5", &format!("{other}\n"));
    assert!(patch.contains("\n+using neu::tooling::Diagnostic;\n"), "{patch}");
    program.published("5", &format!("{found}\n{other}\n"));
}

/// (4) The notes are at two functions that move. Each has its step, and the program is
/// published with both lines.
#[test]
fn wp1134_an_error_with_two_movers_has_the_stay_of_each() {
    let res =
        IN_A_MACRO.res.replace(" struct Keep", " inline int h(unsigned) { return 4; } struct Keep");
    let program = Program { tag: "two", res: &res, ..IN_A_MACRO };
    let want = [("stay", H), ("stay", "stay legacy::h(unsigned int)")];
    one_call(&program.refused("5", ""), ("res.h", 3, 16), &want);
    let patch = program.published("5", &format!("{}\n{}\n", want[0].1, want[1].1));
    assert!(patch.contains("\n+int f() { neu::Keep k; return CALL() + k.k; }\n"), "{patch}");
}

/// The call is in a function that moves, which has the step of the item without the notes. It
/// stays the first one, and that of the function in the notes comes behind it.
#[test]
fn wp1134_a_step_that_the_item_has_goes_before_those_of_the_notes() {
    let main = "#include \"dep/dep.h\"
#include \"res.h\"
namespace legacy { inline int f() { using legacy::h; Keep k; return h(0) + k.k; } }
int main() { return legacy::f() - 2; }
";
    let program = Program { tag: "inside", main, ..DECLARED };
    let want = [("stay", "stay legacy::f()"), ("stay", H)];
    one_call(&program.refused("5", ""), ("m.cpp", 3, 69), &want);
    program.published("5", &format!("{H}\n"));
}

/// The note is at the function that the error is in. The item names it once, as what is around
/// the place, and its `stay` is the one step.
#[test]
fn wp1134_a_noted_unit_around_the_place_is_listed_once() {
    let program = Program {
        tag: "around",
        dep: "namespace neu { inline int h(long){return 1;} }\n",
        res: "#pragma once
namespace legacy { inline int h(unsigned long long x) { using legacy::h; return x ? h(0) : 2; } struct Keep { int k = 0; }; }
",
        main: "#include \"dep/dep.h\"
#include \"res.h\"
int main() { legacy::Keep k; return legacy::h(1ull) - 2 + k.k; }
",
    };
    let ran = program.refused("5", "");
    one_call(&ran, ("res.h", 2, 85), &[("stay", H)]);
    let list = ran.items();
    let named = "legacy::h(unsigned long long)";
    assert_eq!(entities(&items(&list)[0]), [[named, "enclosing", "moves"]], "{list:?}");
    program.published("5", &format!("{H}\n"));
}

/// The first error is in no function that moves, and its note is at `h`. The second one is in
/// `h`, so `h` is also what is near the errors of the reader. The first item names it once.
#[test]
fn wp1134_a_noted_unit_near_the_errors_is_listed_once() {
    let program = Program {
        tag: "near",
        dep: "#pragma once
namespace neu { inline int h(long) { return 1; } inline int g(long) { return 1; } }
",
        res: "#pragma once
namespace legacy { int h(unsigned long long); inline int g(unsigned long long) { return 2; } struct Keep { int k = 0; }; }
",
        main: "#include \"dep/dep.h\"
#include \"res.h\"
namespace app { int f() { using legacy::h; legacy::Keep k; return h(0) + k.k; } }
namespace legacy { int h(unsigned long long) { using legacy::g; return g(0); } }
int main() { return app::f() - 2; }
",
    };
    let ran = program.refused("5", "");
    let list = ran.items();
    let [first, second] = items(&list) else { panic!("{list:?}") };
    let [h, g] = ["legacy::h(unsigned long long)", "legacy::g(unsigned long long)"];
    assert_eq!(at(first), ("m.cpp", 3, 67), "{list:?}");
    assert_eq!(entities(first), [[h, "subject", "moves"]], "{list:?}");
    assert_eq!(lines(first), [("stay", H)], "{list:?}");
    // What makes `h` near: the second error is in it.
    assert_eq!(at(second), ("m.cpp", 4, 72), "{list:?}");
    let both = [[g, "subject", "moves"], [h, "enclosing", "moves"]];
    assert_eq!(entities(second), both, "{list:?}");
    program.published("5", &format!("{H}\nstay {g}\n"));
}

/// (5) The notes are at two functions of the destination, in a read-only file. Neither moves, so
/// neither has a step, and the item has none.
#[test]
fn wp1134_a_declaration_that_stays_has_no_step() {
    let program = Program {
        tag: "resident",
        dep: "#pragma once
namespace neu { inline int g(long) { return 1; } inline int g(unsigned long long) { return 2; } }
",
        res: "#pragma once
inline int g(int) { return 0; }
#define CALL() g(0)
namespace legacy { inline int f() { return CALL(); } struct Keep { int k = 0; }; }
",
        main: "#include \"dep/dep.h\"
#include \"res.h\"
int main() { legacy::Keep k; return legacy::f() + k.k; }
",
    };
    one_call(&program.refused("5", ""), ("res.h", 3, 16), &[]);
}

/// (6) An error without notes: a macro of a read-only file names the old root. The step is that
/// of the class which the name is of, as it was.
#[test]
fn wp1134_an_error_without_notes_has_the_steps_that_it_had() {
    let program = Program {
        tag: "no-notes",
        dep: "#pragma once
namespace neu { struct Here { int h = 0; }; }
#define MAKE() legacy::Keep()
",
        res: "#pragma once\nnamespace legacy { struct Keep { int k = 0; }; }\n",
        main: "#include \"dep/dep.h\"\n#include \"res.h\"\nint main() { return MAKE().k; }\n",
    };
    let ran = program.refused("5", "");
    let list = ran.items();
    let [item] = items(&list) else { panic!("{list:?}") };
    assert_eq!(what(item)[..2], ["spelling", "sema_undeclared_var_use"], "{list:?}");
    assert_eq!(at(item), ("dep.h", 3, 16), "{list:?}");
    assert_eq!(lines(item), [("stay", "stay legacy::Keep")], "{list:?}");
}
