//! WP-636. A judgment rejects a moving unit, and the search has no step left:
//! the unit stays, and the image of the new plan is judged like any other.
//! `migrate_at` runs the program before the run and from the published image,
//! and both must return the same value.
use super::built::{gcc, with_linker};
use super::wp463_ladders::{report, rows};
use super::wp571_split::{Run, migrate_at, migrate_within};
use super::wp584_compilers::{code_at, published};
use super::wp610_equal_texts::pinned;
use super::*;
use std::collections::BTreeSet;

const STANDARDS: [&str; 2] = ["c++20", "c++23"];
const JUDGED: &[&str] = &["--judged-control"];

fn control(summary: &Value) -> &Value {
    report(summary).get("judged_control").unwrap()
}

/// The units that the control kept back, in the order of the judgments, with
/// the reason of the rejection and the readers it came from.
pub(super) fn stays(summary: &Value) -> Vec<(Vec<&str>, &str, Vec<&str>)> {
    let stays = rows(control(summary), "stays").iter().map(|stay| {
        let units = rows(stay, "units");
        let reasons: BTreeSet<_> = units.iter().map(|u| get_str(u, "reason").unwrap()).collect();
        let [reason] = Vec::from_iter(reasons)[..] else { panic!("{units:?}") };
        let readers = rows(stay.get("unpublished").unwrap(), "readers").iter();
        let mains = readers.map(|r| get_str(r, "main").unwrap().rsplit_once('/').unwrap().1);
        (units.iter().map(|u| get_str(u, "name").unwrap()).collect(), reason, mains.collect())
    });
    stays.collect()
}

/// What the search before the first stay spent. A run with this budget ends
/// with that search's answer, and no unit can stay.
pub(super) fn first_search(summary: &Value) -> u64 {
    get_u64(&rows(control(summary), "stays")[0], "judgments").unwrap()
}

fn run(tag: &str, standard: &str, main: &str, extra: &[(&str, &str)], policy: &str) -> Run {
    let tag = format!("wp636-{tag}-{standard}");
    migrate_at(standard, &tag, main, extra, policy, JUDGED, None)
}

/// The read-only header declares in the old namespace too, so the declaration
/// lists fewer units than the summary: only those of the run's own files.
fn one_is_kept(run: &Run) {
    let kept = run.declared.as_ref().unwrap().kept();
    assert_eq!(kept.len(), 1, "{:?}", run.summary);
    assert!(run.side("stayers").contains(&kept[0]) && !run.side("movers").contains(&kept[0]));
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
                assert_eq!(stays(&run.summary), [(vec!["legacy::f()"], "finding", vec!["m.cpp"])]);
                assert_eq!(pinned(&run), ["legacy::f()"], "{tag}");
                assert_eq!(run.side("movers").len(), 2, "{tag}");
                assert!(run.patch.contains("legacy::f() + acme::unrelated()"), "{}", run.patch);
                one_is_kept(&run);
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
            assert_eq!(
                stays(&run.summary),
                [(vec!["legacy::f()"], "finding", vec!["m.cpp"])],
                "{name}"
            );
            let why = control(&run.summary).get("unpublished").unwrap();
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
            one_is_kept(&run);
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
            assert_eq!(
                stays(&run.summary),
                [(vec!["legacy::Q"], "diagnostic", vec!["m.cpp"])],
                "{tag}"
            );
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
    let extra = [("dep/dep.h", &*dep)];
    let run = migrate_within(1, "wp636-budget", main, &extra, "", JUDGED, None);
    assert_eq!(run.stop(), "budget_exhausted", "{:?}", run.summary);
    assert!(run.patch.is_empty() && stays(&run.summary).is_empty(), "{:?}", run.summary);
    assert_eq!(get_u64(control(&run.summary), "judgments"), Some(1));
}

/// `run` published `m.cpp`, its only unit. GCC gives the program the value
/// that `migrate_at` has from Clang, before and after.
fn gcc_agrees(standard: &str, run: &Run) {
    let Some(gcc) = gcc("an image in which a unit stays") else { return };
    for main in [run.root.join("src/m.cpp"), published(&run.root)] {
        assert_eq!(code_at(standard, &run.root, with_linker(&gcc), &main), Some(run.code));
    }
}

/// The declaration of `hv(N)` would move without its definition. It stays,
/// and the template that takes its address still selects it.
#[test]
fn wp636_a_split_function_stays_whole() {
    let main = "#define OPEN namespace legacy
namespace legacy { struct N { int n; }; template<class T> int hv(T) { return 9; } \
template<class T> int look(T t) { int (*p)(T) = &hv; return p(t); } }
#define BOTH(M) OPEN { int hv(N); } namespace M { int hv(N a) { return a.n; } }
BOTH(legacy)
int main() { return legacy::look(legacy::N{3}) - 3; }
";
    for standard in STANDARDS {
        let run = run("split", standard, main, &[], "");
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        assert_eq!(run.code, 6);
        let hv = (vec!["legacy::hv(legacy::N)"], "split", vec!["m.cpp"]);
        assert_eq!(stays(&run.summary), [hv], "{standard}");
        assert_eq!(pinned(&run), ["legacy::hv(legacy::N)"]);
        run.sides_agree();
        gcc_agrees(standard, &run);
    }
}

/// The policy keeps `FE`, whose type is local to `make`. `make` stays too.
#[test]
fn wp636_the_function_behind_a_staying_type_stays_too() {
    for (name, make, unit) in [
        ("lambda", "auto make = [] { enum E { a = 7 }; return a; };", "legacy::make"),
        ("function", "auto make() { enum E { a = 7 }; return a; }", "legacy::make()"),
    ] {
        let main = format!(
            "#define UE(x) using FE::x;
namespace legacy {{ inline {make} using FE = decltype(make()); }}
namespace legacy {{ UE(a) }}
namespace legacy {{ inline int g() {{ return static_cast<int>(a); }} }}
int main() {{ return legacy::g(); }}
namespace legacy {{ int unrelated() {{ return 0; }} }}
"
        );
        let policy = "stay legacy::FE\nstay legacy::a\nstay legacy::g\n";
        for standard in STANDARDS {
            let run = run(&format!("behind-{name}"), standard, &main, &[], policy);
            assert_eq!(run.stop(), "refusal_free", "{name}: {:?}", run.summary);
            assert_eq!(run.code, 7, "{name}");
            assert_eq!(stays(&run.summary), [(vec![unit], "split", vec!["m.cpp"])], "{name}");
            assert_eq!(pinned(&run), [unit], "{name}");
            assert_eq!(run.side("movers").len(), 1, "{name}");
            gcc_agrees(standard, &run);
        }
    }
}

/// Every mover stays, and the run still publishes the one edit that is left:
/// an opening without a declaration. The summary counts no mover.
#[test]
fn wp636_an_empty_opening_is_written_though_every_mover_stays() {
    let main = "#define OPEN namespace legacy
#define BOTH(N) OPEN { } namespace N { void f() {} }
BOTH(legacy)
";
    let user = "namespace legacy { void f(); }\nint main() { legacy::f(); }\n";
    for standard in STANDARDS {
        let run = run("empty", standard, main, &[("b.cpp", user)], "");
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        assert_eq!(stays(&run.summary), [(vec!["legacy::f()"], "split", vec!["b.cpp"])]);
        assert!(run.side("movers").is_empty(), "{:?}", run.summary);
        let edits: Vec<_> = run.patch.lines().filter(|l| l.starts_with(['+', '-'])).collect();
        let edits = &edits[2..];
        assert_eq!(edits, ["-#define OPEN namespace legacy", "+#define OPEN namespace acme"]);
        let text = fs::read_to_string(run.root.join("stdout")).unwrap();
        assert!(text.contains(" 0 movers, 1 stayers"), "{text}");
    }
}

/// STATED LIMIT, not wanted behaviour: a run on the image of the test above.
/// Nothing moves in it, and still it builds an image, one that drops a
/// namespace opening. The run refuses that image instead of saying that there
/// is nothing to do. It did so before any unit could stay after a judgment.
#[test]
fn wp636_limit_a_second_run_on_an_empty_opening_is_rejected() {
    let main = "#define OPEN namespace acme
#define BOTH(N) OPEN { } namespace N { void f() {} }
BOTH(legacy)
";
    let user = "namespace legacy { void f(); }\nint main() { legacy::f(); }\n";
    let run = run("empty-again", "c++23", main, &[("b.cpp", user)], "");
    assert_eq!(run.stop(), "rejected", "{:?}", run.summary);
    assert!(run.patch.is_empty(), "{}", run.patch);
    assert!(run.side("movers").is_empty() && stays(&run.summary).is_empty(), "{:?}", run.summary);
    assert_eq!(get_u64(control(&run.summary), "judgments"), Some(1));
}

/// KNOWN LOST, not wanted behaviour (WP-683). A header has a using-directive
/// of the old namespace, and only what stays opens that namespace, after
/// that header. The plan writes both names there and has no second choice,
/// and the old one does not exist yet. An opening of the old namespace before
/// the directive would be right. In the second program the stay is a policy's.
#[test]
fn wp636_a_stay_behind_a_planned_directive_pair_is_not_published() {
    let headers = [
        ("h.h", "#pragma once\nnamespace legacy { struct Bits { int v = 3; }; }\n"),
        (
            "t.h",
            "#pragma once\n#include \"h.h\"\nnamespace {\nusing namespace legacy;
inline int each(Bits b) { return b.v; }\n}\n",
        ),
    ];
    let directive = headers[1].1.find("legacy;").unwrap() as u64;
    let judged = "#include \"t.h\"\n#include \"late.h\"\n#include \"dep/dep.h\"
int main() { return each(Bits{}) + legacy::Q{}.n; }\n";
    let policy = "#include \"t.h\"\n#include \"late.h\"\nusing namespace legacy;
int legacy::checks = 1;\nint main() { return each(Bits{}) + 3 + checks; }\n";
    let q = "#pragma once\nnamespace legacy { struct Q { int n = 4; }; }\n";
    let checks = "#pragma once\nnamespace legacy { extern int checks; }\n";
    let dep = "#pragma once\nnamespace acme { struct Q { int n = 0; }; }\n";
    for (name, main, late, dep, stay, kept) in [
        ("judged", judged, q, dep, "", &["legacy::Q"][..]),
        ("policy", policy, checks, "#pragma once\n", "stay legacy::checks\n", &[]),
    ] {
        let extra = [headers[0], headers[1], ("late.h", late), ("dep/dep.h", dep)];
        for standard in STANDARDS {
            let run = run(&format!("pair-{name}"), standard, main, &extra, stay);
            assert_eq!(run.stop(), "rejected", "{name}: {:?}", run.summary);
            assert!(run.patch.is_empty(), "{name}: {}", run.patch);
            assert_eq!(run.code, 7, "{name}");
            let units: Vec<_> = stays(&run.summary).into_iter().flat_map(|s| s.0).collect();
            assert_eq!(units, kept, "{name}");
            let why = control(&run.summary).get("unpublished").unwrap();
            let [reader] = rows(why, "readers") else { panic!("{name}: {why:?}") };
            let [row] = rows(reader, "rows") else { panic!("{name}: {reader:?}") };
            let message = get_str(row.get("evidence").unwrap(), "message");
            assert_eq!(message, Some("expected namespace name"), "{name}");
            let sites = rows(report(&run.summary), "sites").iter();
            let at = |s: &&Value| {
                get_str(s, "path").unwrap().ends_with("/t.h") && get_u64(s, "lo") == Some(directive)
            };
            let [site] = sites.filter(at).collect::<Vec<_>>()[..] else { panic!("{name}") };
            assert_eq!(rows(site, "classes"), [Value::Str("proposed".into())], "{name}");
            assert_eq!(get_u64(site, "candidates"), Some(1), "{name}");
        }
    }
}
