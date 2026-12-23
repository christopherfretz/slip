//! WP-636. A judgment rejects a moving unit, and the search has no step left:
//! the unit stays, and the image of the new plan is judged like any other.
//! `migrate_at` runs the program before the run and from the published image,
//! and both must return the same value.
use super::wp463_ladders::{report, rows};
use super::wp571_split::{Run, migrate_at};
use super::wp610_equal_texts::pinned;
use super::*;
use std::collections::BTreeSet;

const STANDARDS: [&str; 2] = ["c++20", "c++23"];
const JUDGED: &[&str] = &["--judged-control"];

fn control(run: &Run) -> &Value {
    report(&run.summary).get("judged_control").unwrap()
}

/// The units that the control kept back, in the order of the judgments, with
/// the reason of the rejection and the readers it came from.
fn stays(run: &Run) -> Vec<(Vec<&str>, &str, Vec<&str>)> {
    let stays = rows(control(run), "stays").iter().map(|stay| {
        let units = rows(stay, "units");
        let reasons: BTreeSet<_> = units.iter().map(|u| get_str(u, "reason").unwrap()).collect();
        let [reason] = Vec::from_iter(reasons)[..] else { panic!("{units:?}") };
        let readers = rows(stay.get("unpublished").unwrap(), "readers").iter();
        let mains = readers.map(|r| get_str(r, "main").unwrap().rsplit_once('/').unwrap().1);
        (units.iter().map(|u| get_str(u, "name").unwrap()).collect(), reason, mains.collect())
    });
    stays.collect()
}

fn run(tag: &str, standard: &str, main: &str, extra: &[(&str, &str)], policy: &str) -> Run {
    let tag = format!("wp636-{tag}-{standard}");
    migrate_at(standard, &tag, main, extra, policy, JUDGED, None)
}

/// A read-only header whose macro names `B`, and a `B` of the destination.
fn header(more: &str, macro_text: &str, size: u32) -> String {
    format!(
        "#pragma once
namespace legacy {{ struct B {{ char c[4]; }}; {more} }}
namespace acme {{ struct B {{ char c[{size}]; }}; }}
#define SIZE() {macro_text}
"
    )
}

const B: (&str, &str) = ("b.cpp", "namespace legacy { int elsewhere() { return 0; } }\n");

/// Only `f` stays, since the macro would name the other `B` in it. That holds
/// also if both have one size: the finding is that another class is named.
#[test]
fn wp636_the_user_of_a_read_only_macro_stays() {
    let one = "namespace legacy { int f() { return SIZE(); } int unrelated() { return 7; } }";
    let apart = "namespace legacy { int f() { return SIZE(); } }
namespace legacy { int unrelated() { return 7; } }";
    for standard in STANDARDS {
        for (name, unit) in [("one", one), ("apart", apart)] {
            for size in [4, 5] {
                let dep = header("", "sizeof(B)", size);
                let main = format!(
                    "#include \"dep/dep.h\"\n{unit}\nint main() {{ \
                     return legacy::f() + legacy::unrelated(); }}\n"
                );
                let extra = [("dep/dep.h", &*dep), B];
                let tag = format!("macro-{name}-{size}");
                let run = run(&tag, standard, &main, &extra, "");
                assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                assert_eq!(run.code, 11, "{tag}");
                assert_eq!(stays(&run), [(vec!["legacy::f()"], "finding", vec!["m.cpp"])]);
                assert_eq!(pinned(&run), ["legacy::f()"], "{tag}");
                assert_eq!(run.side("movers").len(), 2, "{tag}");
                assert!(run.patch.contains("legacy::f() + acme::unrelated()"), "{}", run.patch);
                run.sides_agree();
            }
        }
    }
}

/// The staying unit no longer sees its moved neighbours, and nothing can
/// respell what the macro writes. With `f` staying, its call takes another
/// function or none, so nothing is published. The program returns 5, and the
/// wrong image of the first two returns 9.
#[test]
fn wp636_a_stay_that_changes_what_a_macro_names_is_refused() {
    let use_f = "namespace legacy { int f() { return SIZE(); } }
int main() { return legacy::f(); }
";
    for (name, dep, text, main, reason) in [
        (
            "overload",
            "inline int pick(long) { return 5; }",
            "(sizeof(B) + pick(0))",
            "#include \"dep/dep.h\"\nnamespace legacy { inline int pick(int) { return 1; } }\n",
            "finding",
        ),
        (
            "outer",
            "",
            "(sizeof(B) + k())",
            "inline int k() { return 5; }\n#include \"dep/dep.h\"
namespace legacy { inline int k() { return 1; } }\n",
            "finding",
        ),
        (
            "adl",
            "template <class T> int d(T t, long) { return 5; }",
            "(sizeof(B) + d(S{0}, 0))",
            "#include \"dep/dep.h\"
namespace legacy { struct S { int v; }; inline int d(S, int) { return 1; } }\n",
            "diagnostic",
        ),
    ] {
        let dep = header(dep, text, 5);
        let main = format!("{main}{use_f}");
        for standard in STANDARDS {
            let run = run(&format!("twin-{name}"), standard, &main, &[("dep/dep.h", &dep)], "");
            assert_eq!(run.stop(), "rejected", "{name}: {:?}", run.summary);
            assert_eq!(run.code, 5, "{name}");
            assert!(run.patch.is_empty(), "{name}: {}", run.patch);
            assert_eq!(stays(&run), [(vec!["legacy::f()"], "finding", vec!["m.cpp"])], "{name}");
            let why = control(&run).get("unpublished").unwrap();
            let [reader] = rows(why, "readers") else { panic!("{name}: {why:?}") };
            let reasons: Vec<_> =
                rows(reader, "rows").iter().map(|r| get_str(r, "reason").unwrap()).collect();
            assert!(reasons.contains(&reason), "{name}: {reasons:?}");
        }
    }
}

/// What the staying unit writes itself is written for it: the moved overload,
/// the moved name that an outer one hides, and a call by argument.
#[test]
fn wp636_a_staying_unit_names_its_moved_neighbours() {
    for (name, dep, before, body, expected) in [
        (
            "overload",
            "inline int pick(long) { return 5; }",
            "namespace legacy { inline int pick(int) { return 1; } }",
            "pick(0)",
            "acme::pick(0)",
        ),
        (
            "outer",
            "",
            "inline int k() { return 9; }\nnamespace legacy { inline int k() { return 1; } }",
            "k()",
            "acme::k()",
        ),
        (
            "adl",
            "",
            "namespace legacy { struct S { int v; }; inline int h(S) { return 1; } }
template <class T> int h(T) { return 9; }",
            "h(S{0})",
            "acme::S{0}",
        ),
    ] {
        let dep = header(dep, "sizeof(B)", 5);
        let main = format!(
            "#include \"dep/dep.h\"\n{before}\nnamespace legacy {{ int f() {{ \
             return SIZE() + {body}; }} }}\nint main() {{ return legacy::f(); }}\n"
        );
        for standard in STANDARDS {
            let run = run(&format!("names-{name}"), standard, &main, &[("dep/dep.h", &dep)], "");
            assert_eq!(run.stop(), "refusal_free", "{name}: {:?}", run.summary);
            assert_eq!(run.code, 5, "{name}");
            assert_eq!(pinned(&run), ["legacy::f()"], "{name}");
            assert!(run.patch.contains(expected), "{name}: {}", run.patch);
            run.sides_agree();
        }
    }
}

/// A class of the name is in the destination already, in a read-only file:
/// only the class stays. With `stay legacy::M` the ladder loop stops at an
/// internal error on this program.
#[test]
fn wp636_a_class_that_the_destination_has_already_stays() {
    let dep = "#pragma once\nnamespace acme { struct Q { int n = 0; }; }\n";
    let main = "#include \"dep/dep.h\"
namespace legacy { struct M; struct N; struct Q { int n = 5; }; }
int main() { return legacy::Q{}.n; }
";
    for standard in STANDARDS {
        for (policy, movers) in [("", 2), ("stay legacy::M", 1)] {
            let tag = format!("class-{movers}");
            let run = run(&tag, standard, main, &[("dep/dep.h", dep)], policy);
            assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
            assert_eq!(run.code, 5, "{tag}");
            assert_eq!(stays(&run), [(vec!["legacy::Q"], "diagnostic", vec!["m.cpp"])], "{tag}");
            assert_eq!(pinned(&run), ["legacy::Q"], "{tag}");
            assert_eq!(run.side("movers").len(), movers, "{tag}");
            run.sides_agree();
        }
    }
}

/// `--judge-rounds` bounds the judgments of the whole run, whatever stays.
#[test]
fn wp636_a_stay_takes_its_judgment_from_the_same_budget() {
    let dep = header("", "sizeof(B)", 5);
    let main = "#include \"dep/dep.h\"
namespace legacy { int f() { return SIZE(); } }
namespace legacy { int unrelated() { return 7; } }
int main() { return legacy::f() + legacy::unrelated(); }
";
    let options = ["--judged-control", "--judge-rounds", "1"];
    let run = migrate_at("c++23", "wp636-budget", main, &[("dep/dep.h", &dep)], "", &options, None);
    assert_eq!(run.stop(), "rejected", "{:?}", run.summary);
    assert!(run.patch.is_empty() && stays(&run).is_empty(), "{:?}", run.summary);
    assert_eq!(get_u64(control(&run), "judgments"), Some(1));
}
